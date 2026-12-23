/*
 * Where OpenBSD's interface layer (net/if.c, net/if_ethersubr.c) reaches
 * into the rest of OpenBSD's network stack, which is not here: FreeTNU has
 * its own (kernel/src/net). Three kinds of functions:
 *
 *  - notifications the Rust stack wants: rtm_ifchg (an interface changed);
 *  - bookkeeping for things that do not exist here (routing tables and
 *    labels, interface addresses, multicast routers): nothing to do;
 *  - packet paths above the interface (ARP, IP input, checksum and
 *    segmentation offload on output): never reached, because received
 *    frames leave for the Rust stack in if_freetnu.c before ether_input()
 *    and transmitted frames arrive complete. Reaching one is a bug and
 *    panics, rather than dropping or corrupting traffic silently.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mbuf.h>
#include <sys/proc.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/timetc.h>

#include <net/if.h>
#include <net/if_var.h>
#include <net/route.h>
#include <net/rtable.h>
#include <net/netisr.h>

#include <netinet/in.h>
#include <netinet/in_var.h>
#include <netinet/if_ether.h>
#include <netinet/igmp_var.h>
#include <netinet/ip.h>
#include <netinet/ip_var.h>
#include <netinet/tcp.h>
#include <netinet/tcp_timer.h>
#include <netinet/tcp_var.h>

#include <freetnu.h>

void	freetnu_if_changed(struct ifnet *);
void	freetnu_if_input_done(void);

#define UNREACHED()	panic("%s: OpenBSD's network stack is not in this " \
			    "kernel (see net_stubs.c)", __func__)

/* ---- notifications ---- */

/* flags, link state, speed or MTU of an interface changed */
void
rtm_ifchg(struct ifnet *ifp)
{
	freetnu_if_changed(ifp);
}

void
rtm_ifannounce(struct ifnet *ifp, int what)
{
}

/* the network that was joined changed: the link state says so already */
void
rtm_80211info(struct ifnet *ifp, struct if_ieee80211_data *ifie)
{
}

/*
 * if_input_process() calls this when it has passed a batch of received
 * frames up: the moment for FreeTNU's stack to work on them.
 */
void
tcp_input_mlist(struct mbuf_list *ml, int af)
{
	if (af == AF_INET)
		freetnu_if_input_done();
}

/* ---- things that do not exist here ---- */

int
rt_if_track(struct ifnet *ifp)
{
	return (0);
}

int
rtable_add(unsigned int id)
{
	return (id == 0 ? 0 : EINVAL);
}

int
rtable_exists(unsigned int rtableid)
{
	return (rtableid == 0);
}

int
rtable_empty(unsigned int rtableid)
{
	return (1);
}

unsigned int
rtable_l2(unsigned int rtableid)
{
	return (0);
}

unsigned int
rtable_loindex(unsigned int rtableid)
{
	return (0);
}

void
rtable_l2set(unsigned int rtableid, unsigned int rdomain, unsigned int loifidx)
{
}

struct rtentry *
rtable_lookup(unsigned int rtableid, const struct sockaddr *dst,
    const struct sockaddr *mask, const struct sockaddr *gateway, uint8_t prio)
{
	return (NULL);
}

struct rtentry *
rtable_iterate(struct rtentry *rt0)
{
	return (NULL);
}

u_int16_t
rtlabel_name2id(const char *name)
{
	return (0);
}

const char *
rtlabel_id2name(u_int16_t id, char *rtlabelbuf, size_t sz)
{
	return (NULL);
}

void
rtlabel_unref(u_int16_t id)
{
}

struct ifaddr *
ifaref(struct ifaddr *ifa)
{
	return (ifa);
}

void
ifafree(struct ifaddr *ifa)
{
}

void
in_ifdetach(struct ifnet *ifp)
{
}

void
rti_delete(struct ifnet *ifp)
{
}

void
arp_rtrequest(struct ifnet *ifp, int req, struct rtentry *rt)
{
}

/* the kernel's generator needs no help from packet arrival times */
void
enqueue_randomness(unsigned int val)
{
}

/* interface cloners may still register: nothing here ends that phase */
int	pdevinit_done;

/* requests come from the kernel itself, on behalf of root */
int
suser(struct proc *p)
{
	return (0);
}

struct cpumem *tcpcounters;

/* ---- packet paths above the interface: not reached ---- */

void
arpintr(void)
{
	UNREACHED();
}

void
ipintr(void)
{
	UNREACHED();
}

void
arpinput(struct ifnet *ifp, struct mbuf *m, struct netstack *ns)
{
	UNREACHED();
}

void
revarpinput(struct ifnet *ifp, struct mbuf *m, struct netstack *ns)
{
	UNREACHED();
}

void
ipv4_input(struct ifnet *ifp, struct mbuf *m, struct netstack *ns)
{
	UNREACHED();
}

int
arpresolve(struct ifnet *ifp, struct rtentry *rt0, struct mbuf *m,
    struct sockaddr *dst, u_char *desten)
{
	UNREACHED();
}

void
in_hdr_cksum_out(struct mbuf *m, struct ifnet *ifp)
{
	UNREACHED();
}

void
in_proto_cksum_out(struct mbuf *m, struct ifnet *ifp)
{
	UNREACHED();
}

int
tcp_if_output_tso(struct ifnet *ifp, struct mbuf **mp, struct sockaddr *dst,
    struct rtentry *rt, uint32_t ifcap, u_int mtu)
{
	UNREACHED();
}

/*
 * Merging received TCP segments: a driver that would do it asks here for
 * the last one. Each segment goes up as it came.
 */
void
tcp_softlro_glue(struct mbuf_list *ml, struct mbuf *mtail, struct ifnet *ifp)
{
	ml_enqueue(ml, mtail);
}

void
in_delayed_cksum(struct mbuf *m)
{
	UNREACHED();
}

/* a network card's clock as the time source: the kernel has its own */
void
tc_init(struct timecounter *tc)
{
}

/* ---- small functions whose OpenBSD files are not here ---- */

/*
 * The sum of an IPv4 pseudo header, not folded to its final form (drivers
 * with TCP segmentation offload seed th_sum with it).
 */
uint16_t
in_cksum_phdr(uint32_t src, uint32_t dst, uint32_t lenproto)
{
	uint32_t sum;

	sum = lenproto +
	    (uint16_t)(src >> 16) + (uint16_t)src +
	    (uint16_t)(dst >> 16) + (uint16_t)dst;
	sum = (uint16_t)(sum >> 16) + (uint16_t)sum;
	sum = (uint16_t)(sum >> 16) + (uint16_t)sum;
	return (sum);
}

/* kern/kern_time.c: has `mininterval' passed since `lasttime'? */
int
ratecheck(struct timeval *lasttime, const struct timeval *mininterval)
{
	struct timeval tv, delta;
	int rv = 0;

	getmicrouptime(&tv);
	timersub(&tv, lasttime, &delta);
	if (timercmp(&delta, mininterval, >=) ||
	    (lasttime->tv_sec == 0 && lasttime->tv_usec == 0)) {
		*lasttime = tv;
		rv = 1;
	}
	return (rv);
}

void
sched_unpeg_curproc(void)
{
}

int
copyinstr(const void *uaddr, void *kaddr, size_t len, size_t *done)
{
	char *k = kaddr;
	size_t i;

	for (i = 0; i < len; i++) {
		if (copyin((const char *)uaddr + i, k + i, 1) != 0)
			return (EFAULT);
		if (k[i] == '\0') {
			if (done != NULL)
				*done = i + 1;
			return (0);
		}
	}
	if (done != NULL)
		*done = len;
	return (ENAMETOOLONG);
}

int
copyoutstr(const void *kaddr, void *uaddr, size_t len, size_t *done)
{
	size_t n = strnlen(kaddr, len);

	if (n == len)
		return (ENAMETOOLONG);
	if (done != NULL)
		*done = n + 1;
	return (copyout(kaddr, uaddr, n + 1));
}
