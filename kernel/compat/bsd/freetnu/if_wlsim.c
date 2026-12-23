/*
 * wlsim: a wireless card that does not exist, for testing net80211 and the
 * way networks are joined on machines without a radio (boot option
 * `wlansim`). The access points at the other end, with their half of the
 * WPA2 handshake, encryption and a DHCP server, are in Rust and share no
 * code with OpenBSD's: kernel/src/drivers/net/wlsim.rs.
 *
 * It is as small as a driver for net80211 can be: one 802.11b/g/n station
 * without hardware encryption.
 */
#include "bpfilter.h"

#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mbuf.h>
#include <sys/socket.h>
#include <sys/sockio.h>
#include <sys/device.h>
#include <sys/timeout.h>

#include <net/if.h>
#include <net/if_media.h>

#include <netinet/in.h>
#include <netinet/if_ether.h>

#include <net80211/ieee80211_var.h>

#include <freetnu.h>

#define WLSIM_TICK	10	/* ms between looks for received frames */
#define WLSIM_DWELL	150	/* ms on each channel of a scan */

/* In Rust. */
int	freetnu_wlsim_probe(uint8_t *);
void	freetnu_wlsim_tx(const void *, size_t);
size_t	freetnu_wlsim_rx(void *, size_t);
void	freetnu_wlsim_channel(int);

void	freetnu_wlsim_attach(void);

static struct wlsim_softc {
	struct ieee80211com	 sc_ic;
	struct timeout		 sc_scan;
	struct timeout		 sc_rx;
	int			 (*sc_newstate)(struct ieee80211com *,
				    enum ieee80211_state, int);
} wlsim_softc;

static void
wlsim_scan(void *arg)
{
	struct ifnet *ifp = arg;
	int s = splnet();

	if (((struct ieee80211com *)ifp)->ic_state == IEEE80211_S_SCAN)
		ieee80211_next_scan(ifp);
	splx(s);
}

static int
wlsim_newstate(struct ieee80211com *ic, enum ieee80211_state nstate, int arg)
{
	struct wlsim_softc *sc = &wlsim_softc;

	timeout_del(&sc->sc_scan);
	if (nstate == IEEE80211_S_SCAN || nstate == IEEE80211_S_AUTH)
		freetnu_wlsim_channel(ieee80211_chan2ieee(ic,
		    ic->ic_bss->ni_chan));
	if (nstate == IEEE80211_S_SCAN)
		timeout_add_msec(&sc->sc_scan, WLSIM_DWELL);
	return ((*sc->sc_newstate)(ic, nstate, arg));
}

static void
wlsim_receive(void *arg)
{
	static uint8_t frame[2400];
	struct ifnet *ifp = arg;
	struct ieee80211com *ic = (void *)ifp;
	struct mbuf_list ml = MBUF_LIST_INITIALIZER();
	struct ieee80211_rxinfo rxi;
	struct ieee80211_node *ni;
	struct mbuf *m;
	size_t len;
	int s = splnet();

	if (!ISSET(ifp->if_flags, IFF_RUNNING)) {
		splx(s);
		return;
	}
	while ((len = freetnu_wlsim_rx(frame, sizeof(frame))) != 0) {
		MGETHDR(m, M_DONTWAIT, MT_DATA);
		if (m == NULL)
			break;
		MCLGETL(m, M_DONTWAIT, sizeof(frame));
		if (!ISSET(m->m_flags, M_EXT)) {
			m_freem(m);
			break;
		}
		memcpy(mtod(m, void *), frame, len);
		m->m_len = m->m_pkthdr.len = len;
		memset(&rxi, 0, sizeof(rxi));
		rxi.rxi_rssi = 48;
		ni = ieee80211_find_rxnode(ic, mtod(m, void *));
		ieee80211_inputm(ifp, m, ni, &rxi, &ml);
		ieee80211_release_node(ic, ni);
	}
	if_input(ifp, &ml);
	timeout_add_msec(&wlsim_softc.sc_rx, WLSIM_TICK);
	splx(s);
}

static void
wlsim_start(struct ifnet *ifp)
{
	static uint8_t frame[2400];
	struct ieee80211com *ic = (void *)ifp;
	struct ieee80211_frame *wh;
	struct ieee80211_node *ni;
	struct ether_header *eh;
	struct ieee80211_key *k;
	struct mbuf *m;

	for (;;) {
		m = mq_dequeue(&ic->ic_mgtq);
		if (m != NULL) {
			ni = m->m_pkthdr.ph_cookie;
		} else {
			if (ic->ic_state != IEEE80211_S_RUN)
				break;
			m = ifq_dequeue(&ifp->if_snd);
			if (m == NULL)
				break;
			if (m->m_len < sizeof(*eh) &&
			    (m = m_pullup(m, sizeof(*eh))) == NULL)
				continue;
			m = ieee80211_encap(ifp, m, &ni);
			if (m == NULL)
				continue;
		}
		wh = mtod(m, struct ieee80211_frame *);
		if (wh->i_fc[1] & IEEE80211_FC1_PROTECTED) {
			k = ieee80211_get_txkey(ic, wh, ni);
			m = ieee80211_encrypt(ic, m, k);
		}
		if (m != NULL && m->m_pkthdr.len <= sizeof(frame)) {
			m_copydata(m, 0, m->m_pkthdr.len, frame);
			freetnu_wlsim_tx(frame, m->m_pkthdr.len);
		}
		m_freem(m);
		ieee80211_release_node(ic, ni);
	}
}

static int
wlsim_ioctl(struct ifnet *ifp, u_long cmd, caddr_t data)
{
	struct ieee80211com *ic = (void *)ifp;
	struct wlsim_softc *sc = &wlsim_softc;
	int error = 0, s = splnet();

	switch (cmd) {
	case SIOCSIFADDR:
	case SIOCSIFFLAGS:
		if (ISSET(ifp->if_flags, IFF_UP) &&
		    !ISSET(ifp->if_flags, IFF_RUNNING)) {
			ifp->if_flags |= IFF_RUNNING;
			timeout_add_msec(&sc->sc_rx, WLSIM_TICK);
			ieee80211_begin_scan(ifp);
		} else if (!ISSET(ifp->if_flags, IFF_UP) &&
		    ISSET(ifp->if_flags, IFF_RUNNING)) {
			ieee80211_new_state(ic, IEEE80211_S_INIT, -1);
			ifp->if_flags &= ~IFF_RUNNING;
			timeout_del(&sc->sc_rx);
		}
		break;
	default:
		error = ieee80211_ioctl(ifp, cmd, data);
	}
	if (error == ENETRESET)
		error = 0;
	splx(s);
	return (error);
}

void
freetnu_wlsim_attach(void)
{
	struct wlsim_softc *sc = &wlsim_softc;
	struct ieee80211com *ic = &sc->sc_ic;
	struct ifnet *ifp = &ic->ic_if;
	int i;

	if (!freetnu_wlsim_probe(ic->ic_myaddr))
		return;

	timeout_set(&sc->sc_scan, wlsim_scan, ifp);
	timeout_set(&sc->sc_rx, wlsim_receive, ifp);

	ic->ic_phytype = IEEE80211_T_OFDM;
	ic->ic_opmode = IEEE80211_M_STA;
	ic->ic_state = IEEE80211_S_INIT;
	ic->ic_caps = IEEE80211_C_RSN | IEEE80211_C_SHSLOT |
	    IEEE80211_C_SHPREAMBLE;
	ic->ic_htcaps = IEEE80211_HTCAP_SGI20;
	ic->ic_sup_mcs[0] = 0xff;
	ic->ic_tx_mcs_set = IEEE80211_TX_MCS_SET_DEFINED;
	ic->ic_sup_rates[IEEE80211_MODE_11B] = ieee80211_std_rateset_11b;
	ic->ic_sup_rates[IEEE80211_MODE_11G] = ieee80211_std_rateset_11g;
	for (i = 1; i <= 13; i++) {
		ic->ic_channels[i].ic_freq =
		    ieee80211_ieee2mhz(i, IEEE80211_CHAN_2GHZ);
		ic->ic_channels[i].ic_flags = IEEE80211_CHAN_CCK |
		    IEEE80211_CHAN_OFDM | IEEE80211_CHAN_DYN |
		    IEEE80211_CHAN_2GHZ | IEEE80211_CHAN_HT;
	}

	ifp->if_softc = NULL;		/* no struct device */
	ifp->if_flags = IFF_BROADCAST | IFF_SIMPLEX | IFF_MULTICAST;
	ifp->if_ioctl = wlsim_ioctl;
	ifp->if_start = wlsim_start;
	strlcpy(ifp->if_xname, "wlsim0", IFNAMSIZ);

	if_attach(ifp);
	ieee80211_ifattach(ifp);
	sc->sc_newstate = ic->ic_newstate;
	ic->ic_newstate = wlsim_newstate;
	ieee80211_media_init(ifp, ieee80211_media_change,
	    ieee80211_media_status);
}
