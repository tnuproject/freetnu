/*
 * Between OpenBSD's interface layer and FreeTNU's network stack
 * (kernel/src/drivers/net/bsd.rs).
 *
 * An Ethernet driver from OpenBSD ends its attach with ether_ifattach().
 * From there on the interface belongs to FreeTNU's stack: it appears there
 * under the driver's own name (em0, vmx1), received frames go to it
 * instead of ether_input(), and what it sends enters at if_enqueue(). ARP,
 * IP, routing and sockets of OpenBSD are not here at all (net_stubs.c).
 *
 * What the stack asks of an interface (up, down, promiscuous, MTU) is
 * done by a task on systq, not where it is asked: the drivers' ioctl
 * routines sleep, and the stack asks with its own lock held.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mbuf.h>
#include <sys/socket.h>
#include <sys/sockio.h>
#include <sys/malloc.h>
#include <sys/device.h>
#include <sys/task.h>
#include <sys/timeout.h>
#include <sys/queue.h>

#include <net/if.h>
#include <net/if_var.h>
#include <net/if_media.h>
#include <net/if_types.h>

#include <netinet/in.h>
#include <netinet/if_ether.h>

#include <dev/pci/pcireg.h>
#include <dev/pci/pcivar.h>

#include <freetnu.h>

void	freetnu_ether_ifattach(struct ifnet *);
void	freetnu_ether_ifdetach(struct ifnet *);
void	freetnu_if_changed(struct ifnet *);
void	freetnu_if_input_done(void);

long	nmbclust = 16384;	/* clusters: 32 MiB of 2k ones at most */

struct freetnu_if {
	TAILQ_ENTRY(freetnu_if)	 fi_list;
	struct ifnet		*fi_ifp;
	uint32_t		 fi_index;	/* in FreeTNU's stack */
	int			 fi_dead;
	struct task		 fi_task;
	struct timeout		 fi_retry;
	int			 fi_tries;

	/* asked by the stack */
	int			 fi_want_up;
	int			 fi_want_promisc;
	u_int			 fi_want_mtu;	/* 0: as it is */
	int			 fi_allmulti;	/* done */

	/* last seen, for the stack to read at any time */
	int			 fi_link;	/* LINK_STATE_* */
	uint64_t		 fi_baudrate;
	uint64_t		 fi_media;	/* active media word, 0 unknown */
	int			 fi_error;	/* of the last attempt to go up */
};

TAILQ_HEAD(, freetnu_if) freetnu_ifs = TAILQ_HEAD_INITIALIZER(freetnu_ifs);

/* In Rust. */
uint32_t freetnu_net_attach(struct freetnu_if *, const char *name,
	    const uint8_t *mac, uint32_t mtu);
void	freetnu_net_detach(uint32_t);
void	freetnu_net_input(uint32_t, const void *, size_t);
void	freetnu_net_poll(void);

/* Called from Rust. */
int	freetnu_if_transmit(struct freetnu_if *, const void *, size_t);
void	freetnu_if_request(struct freetnu_if *, int, long);
int	freetnu_if_state(struct freetnu_if *, int);
void	freetnu_if_counters(struct freetnu_if *, uint64_t *);
int	freetnu_if_describe(struct freetnu_if *, char *, size_t);
int	freetnu_if_location(struct freetnu_if *);
struct freetnu_if *freetnu_if_next(struct freetnu_if *);

static void	freetnu_if_task(void *);
static void	freetnu_if_retry(void *);

static struct freetnu_if *
freetnu_if_find(struct ifnet *ifp)
{
	struct freetnu_if *fi;

	TAILQ_FOREACH(fi, &freetnu_ifs, fi_list)
		if (fi->fi_ifp == ifp)
			return (fi);
	return (NULL);
}

/*
 * A received frame, from if_input_process() in the softnet thread. The
 * stack copies what it keeps, so a frame in one piece is handed over
 * where it lies.
 */
static void
freetnu_ether_input(struct ifnet *ifp, struct mbuf *m, struct netstack *ns)
{
	static uint8_t whole[MAXMCLBYTES + ETHER_VLAN_ENCAP_LEN];
	struct freetnu_if *fi = freetnu_if_find(ifp);
	struct ether_vlan_header *evl;
	size_t len = m->m_pkthdr.len;

	if (fi == NULL || fi->fi_dead || len < ETHER_HDR_LEN ||
	    len > MAXMCLBYTES) {
		m_freem(m);
		return;
	}

	if (ISSET(m->m_flags, M_VLANTAG)) {
		/* the card took the tag out of the frame: put it back */
		m_copydata(m, 0, ETHER_ADDR_LEN * 2, whole);
		evl = (struct ether_vlan_header *)whole;
		evl->evl_encap_proto = htons(ETHERTYPE_VLAN);
		evl->evl_tag = htons(m->m_pkthdr.ether_vtag);
		m_copydata(m, ETHER_ADDR_LEN * 2, len - ETHER_ADDR_LEN * 2,
		    whole + ETHER_ADDR_LEN * 2 + ETHER_VLAN_ENCAP_LEN);
		freetnu_net_input(fi->fi_index, whole,
		    len + ETHER_VLAN_ENCAP_LEN);
	} else if (m->m_next == NULL) {
		freetnu_net_input(fi->fi_index, mtod(m, void *), len);
	} else {
		m_copydata(m, 0, len, whole);
		freetnu_net_input(fi->fi_index, whole, len);
	}
	m_freem(m);
}

/* A batch of received frames has been handed over: timers, loopback. */
void
freetnu_if_input_done(void)
{
	freetnu_net_poll();
}

/*
 * A frame to send, complete with its Ethernet header. Any context: an
 * interrupt too (the stack's timers run from the clock).
 */
int
freetnu_if_transmit(struct freetnu_if *fi, const void *frame, size_t len)
{
	struct ifnet *ifp = fi->fi_ifp;
	struct mbuf *m;

	if (fi->fi_dead || !ISSET(ifp->if_flags, IFF_RUNNING))
		return (ENETDOWN);
	if (len < ETHER_HDR_LEN || len > MAXMCLBYTES)
		return (EMSGSIZE);

	MGETHDR(m, M_DONTWAIT, MT_DATA);
	if (m == NULL)
		return (ENOBUFS);
	if (len > MHLEN) {
		MCLGETL(m, M_DONTWAIT, len);
		if (!ISSET(m->m_flags, M_EXT)) {
			m_freem(m);
			return (ENOBUFS);
		}
	}
	memcpy(mtod(m, void *), frame, len);
	m->m_len = m->m_pkthdr.len = len;

	return (if_enqueue(ifp, m));
}

void
freetnu_ether_ifattach(struct ifnet *ifp)
{
	struct arpcom *ac = (struct arpcom *)ifp;
	struct freetnu_if *fi;

	fi = malloc(sizeof(*fi), M_DEVBUF, M_WAITOK | M_ZERO);
	fi->fi_ifp = ifp;
	fi->fi_link = ifp->if_link_state;
	task_set(&fi->fi_task, freetnu_if_task, fi);
	timeout_set(&fi->fi_retry, freetnu_if_retry, fi);
	TAILQ_INSERT_TAIL(&freetnu_ifs, fi, fi_list);

	ifp->if_input = freetnu_ether_input;
	/*
	 * A frame goes to the driver when it is queued, not when sixteen
	 * have gathered or the softnet thread has run: the stack above
	 * sends one frame at a time and waits for the answer.
	 */
	ifp->if_txmit = 1;

	fi->fi_index = freetnu_net_attach(fi, ifp->if_xname, ac->ac_enaddr,
	    ifp->if_mtu);
}

void
freetnu_ether_ifdetach(struct ifnet *ifp)
{
	struct freetnu_if *fi = freetnu_if_find(ifp);

	if (fi == NULL)
		return;
	fi->fi_dead = 1;
	freetnu_net_detach(fi->fi_index);
	timeout_del(&fi->fi_retry);
	task_del(systq, &fi->fi_task);
	/*
	 * The record stays: the stack may still hold its address, and
	 * interfaces do not come and go often enough for this to matter.
	 */
}

/* rtm_ifchg(): link state, flags, address or MTU of an interface changed. */
void
freetnu_if_changed(struct ifnet *ifp)
{
	struct freetnu_if *fi = freetnu_if_find(ifp);

	if (fi == NULL || fi->fi_dead)
		return;
	fi->fi_link = ifp->if_link_state;
	fi->fi_baudrate = ifp->if_baudrate;
	/* the media needs the driver's ioctl, which may sleep */
	task_add(systq, &fi->fi_task);
}

#define FREETNU_IF_UP		0
#define FREETNU_IF_PROMISC	1
#define FREETNU_IF_MTU		2
#define FREETNU_IF_LINK		3
#define FREETNU_IF_MBPS		4
#define FREETNU_IF_HARDMTU	5
#define FREETNU_IF_RUNNING	6
#define FREETNU_IF_ERROR	7
#define FREETNU_IF_TXQUEUES	8
#define FREETNU_IF_RXQUEUES	9
#define FREETNU_IF_DUPLEX	10

void
freetnu_if_request(struct freetnu_if *fi, int what, long value)
{
	switch (what) {
	case FREETNU_IF_UP:
		fi->fi_want_up = value != 0;
		fi->fi_tries = 0;
		break;
	case FREETNU_IF_PROMISC:
		fi->fi_want_promisc = value != 0;
		break;
	case FREETNU_IF_MTU:
		fi->fi_want_mtu = value;
		break;
	default:
		return;
	}
	if (!fi->fi_dead)
		task_add(systq, &fi->fi_task);
}

int
freetnu_if_state(struct freetnu_if *fi, int what)
{
	struct ifnet *ifp = fi->fi_ifp;
	uint64_t baud;

	switch (what) {
	case FREETNU_IF_UP:
		return (ISSET(ifp->if_flags, IFF_UP) != 0);
	case FREETNU_IF_RUNNING:
		return (ISSET(ifp->if_flags, IFF_RUNNING) != 0);
	case FREETNU_IF_PROMISC:
		return (ISSET(ifp->if_flags, IFF_PROMISC) != 0);
	case FREETNU_IF_MTU:
		return (ifp->if_mtu);
	case FREETNU_IF_HARDMTU:
		return (ifp->if_hardmtu);
	case FREETNU_IF_LINK:
		/*
		 * 1 up, 0 down. A driver that never reports its link has
		 * one as far as anybody can tell.
		 */
		return (!fi->fi_dead && ISSET(ifp->if_flags, IFF_RUNNING) &&
		    LINK_STATE_IS_UP(fi->fi_link));
	case FREETNU_IF_MBPS:
		baud = fi->fi_baudrate;
		if (baud == 0 && fi->fi_media != 0)
			baud = ifmedia_baudrate(fi->fi_media);
		return (baud / 1000000);
	case FREETNU_IF_DUPLEX:
		/* 2 full, 1 half, 0 unknown */
		if (fi->fi_link == LINK_STATE_FULL_DUPLEX ||
		    (fi->fi_media & IFM_FDX))
			return (2);
		if (fi->fi_link == LINK_STATE_HALF_DUPLEX ||
		    (fi->fi_media & IFM_HDX))
			return (1);
		return (0);
	case FREETNU_IF_ERROR:
		return (fi->fi_error);
	case FREETNU_IF_TXQUEUES:
		return (ifp->if_nifqs);
	case FREETNU_IF_RXQUEUES:
		return (ifp->if_niqs);
	}
	return (-1);
}

/*
 * Counters as OpenBSD keeps them: packets in, packets out, bytes in, bytes
 * out, input errors, output errors, input drops, output drops,
 * collisions.
 */
void
freetnu_if_counters(struct freetnu_if *fi, uint64_t *c)
{
	struct if_data d;

	if_getdata(fi->fi_ifp, &d);
	c[0] = d.ifi_ipackets;
	c[1] = d.ifi_opackets;
	c[2] = d.ifi_ibytes;
	c[3] = d.ifi_obytes;
	c[4] = d.ifi_ierrors;
	c[5] = d.ifi_oerrors;
	c[6] = d.ifi_iqdrops;
	c[7] = d.ifi_oqdrops;
	c[8] = d.ifi_collisions;
}

static const struct ifmedia_description freetnu_ifm_subtypes[] =
    IFM_SUBTYPE_DESCRIPTIONS;

/* "1000baseT full-duplex", as ifconfig(8) would print the active media. */
int
freetnu_if_describe(struct freetnu_if *fi, char *buf, size_t len)
{
	const struct ifmedia_description *d;
	const char *name = NULL;
	uint64_t w = fi->fi_media;

	if (w == 0 || IFM_SUBTYPE(w) == IFM_NONE)
		return (snprintf(buf, len, "%s", ""));
	for (d = freetnu_ifm_subtypes; d->ifmt_string != NULL; d++)
		if (IFM_TYPE_MATCH(d->ifmt_word, w) &&
		    IFM_SUBTYPE(d->ifmt_word) == IFM_SUBTYPE(w)) {
			name = d->ifmt_string;
			break;
		}
	if (name == NULL)
		return (snprintf(buf, len, "media %#llx",
		    (unsigned long long)w));
	return (snprintf(buf, len, "%s%s", name,
	    (w & IFM_FDX) ? " full-duplex" : (w & IFM_HDX) ? " half-duplex" :
	    ""));
}

/*
 * Where the device of an interface is: bus << 16 | device << 8 | function,
 * or -1 when it is not a PCI device. The softc of every driver starts with
 * its struct device, and pci(4) keeps the tag of each child.
 */
int
freetnu_if_location(struct freetnu_if *fi)
{
	struct device *dv = fi->fi_ifp->if_softc, *parent;
	struct pci_softc *sc;
	struct pci_dev *pd;
	int bus, dev, func;

	if (dv == NULL || (parent = dv->dv_parent) == NULL ||
	    parent->dv_cfdata == NULL ||
	    strcmp(parent->dv_cfdata->cf_driver->cd_name, "pci") != 0)
		return (-1);
	sc = (struct pci_softc *)parent;
	LIST_FOREACH(pd, &sc->sc_devs, pd_next)
		if (pd->pd_dev == dv) {
			pci_decompose_tag(sc->sc_pc, pd->pd_tag, &bus, &dev,
			    &func);
			return (bus << 16 | dev << 8 | func);
		}
	return (-1);
}

struct freetnu_if *
freetnu_if_next(struct freetnu_if *fi)
{
	return (fi == NULL ? TAILQ_FIRST(&freetnu_ifs) :
	    TAILQ_NEXT(fi, fi_list));
}

static void
freetnu_if_retry(void *arg)
{
	struct freetnu_if *fi = arg;

	if (!fi->fi_dead)
		task_add(systq, &fi->fi_task);
}

/*
 * Make the interface what the stack asked for, and look at it again. Runs
 * in the systq thread.
 */
static void
freetnu_if_task(void *arg)
{
	struct freetnu_if *fi = arg;
	struct ifnet *ifp = fi->fi_ifp;
	struct ifreq ifr;
	struct ifmediareq ifmr;
	struct sockaddr_in *sin;
	int flags, error;

	if (fi->fi_dead)
		return;

	memset(&ifr, 0, sizeof(ifr));
	strlcpy(ifr.ifr_name, ifp->if_xname, sizeof(ifr.ifr_name));

	if (!fi->fi_allmulti) {
		/*
		 * Every multicast frame: the stack above keeps no list of
		 * groups for its interfaces and filters what arrives. All
		 * of IPv4's multicast addresses are a range, and a range
		 * makes every driver receive them all (ac_multirangecnt).
		 */
		sin = satosin(&ifr.ifr_addr);
		sin->sin_len = sizeof(*sin);
		sin->sin_family = AF_INET;
		sin->sin_addr.s_addr = INADDR_ANY;
		NET_LOCK();
		error = (*ifp->if_ioctl)(ifp, SIOCADDMULTI, (caddr_t)&ifr);
		NET_UNLOCK();
		if (error != 0 && error != ENETRESET)
			printf("%s: cannot receive multicast frames: "
			    "error %d\n", ifp->if_xname, error);
		fi->fi_allmulti = 1;
		memset(&ifr.ifr_addr, 0, sizeof(ifr.ifr_addr));
	}

	if (fi->fi_want_mtu != 0 && fi->fi_want_mtu != ifp->if_mtu) {
		ifr.ifr_mtu = fi->fi_want_mtu;
		error = ifioctl(NULL, SIOCSIFMTU, (caddr_t)&ifr, curproc);
		if (error != 0)
			printf("%s: MTU %u refused: error %d\n",
			    ifp->if_xname, fi->fi_want_mtu, error);
		fi->fi_want_mtu = 0;
	}

	flags = ifp->if_flags & ~(IFF_UP | IFF_PROMISC);
	if (fi->fi_want_up)
		flags |= IFF_UP;
	if (fi->fi_want_promisc)
		flags |= IFF_PROMISC;
	if (flags != ifp->if_flags ||
	    (fi->fi_want_up && !ISSET(ifp->if_flags, IFF_RUNNING))) {
		ifr.ifr_flags = flags;
		error = ifioctl(NULL, SIOCSIFFLAGS, (caddr_t)&ifr, curproc);
		if (error == 0 && fi->fi_want_up &&
		    !ISSET(ifp->if_flags, IFF_RUNNING))
			error = EIO;	/* its init routine gave up */
		if (error != 0 && fi->fi_want_up) {
			/*
			 * Firmware that is not there yet (the root file
			 * system comes later than the drivers) is the
			 * usual reason: a few more tries, then silence.
			 */
			if (fi->fi_error != error)
				printf("%s: cannot be brought up: error %d\n",
				    ifp->if_xname, error);
			if (ISSET(ifp->if_flags, IFF_UP)) {
				ifr.ifr_flags = ifp->if_flags & ~IFF_UP;
				(void)ifioctl(NULL, SIOCSIFFLAGS,
				    (caddr_t)&ifr, curproc);
			}
			if (fi->fi_tries++ < 6)
				timeout_add_sec(&fi->fi_retry, 5);
		}
		fi->fi_error = error;
	}

	memset(&ifmr, 0, sizeof(ifmr));
	strlcpy(ifmr.ifm_name, ifp->if_xname, sizeof(ifmr.ifm_name));
	NET_LOCK();
	error = (*ifp->if_ioctl)(ifp, SIOCGIFMEDIA, (caddr_t)&ifmr);
	NET_UNLOCK();
	fi->fi_media = (error == 0 && (ifmr.ifm_status & IFM_AVALID) &&
	    (ifmr.ifm_status & IFM_ACTIVE)) ? ifmr.ifm_active : 0;
	fi->fi_link = ifp->if_link_state;
	fi->fi_baudrate = ifp->if_baudrate;
}
