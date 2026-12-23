/*
 * Joining wireless networks, for FreeTNU's `wifi` command.
 *
 * A wireless driver from OpenBSD brings net80211(9) with it: scanning,
 * association, the WPA2 handshake, encryption, rates and aggregation all
 * happen there and in the driver. FreeTNU's stack sees an interface that
 * takes Ethernet frames and has a link once the network is joined; what is
 * left to do is what ifconfig(8) does on OpenBSD: say which network, with
 * which key, and list what is in range.
 *
 * As in if_freetnu.c, requests are noted here and carried out by a task on
 * systq. The radio is off until somebody wants it: a card without a
 * network to join would scan for ever.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mbuf.h>
#include <sys/socket.h>
#include <sys/sockio.h>
#include <sys/device.h>
#include <sys/task.h>
#include <sys/timeout.h>
#include <sys/queue.h>

#include <net/if.h>
#include <net/if_var.h>
#include <net/if_media.h>

#include <netinet/in.h>
#include <netinet/if_ether.h>

#include <net80211/ieee80211_var.h>
#include <net80211/ieee80211_ioctl.h>
#include <net80211/ieee80211_priv.h>

#include <freetnu.h>
#include <freetnu/if_freetnu.h>

/* how long the radio stays on for a scan nobody followed up, seconds */
#define FREETNU_SCAN_TIME	30

/* Shared with kernel/src/drivers/net/bsd.rs. */
struct freetnu_wlan_node {
	uint8_t		 n_bssid[IEEE80211_ADDR_LEN];
	uint8_t		 n_ssid_len;
	uint8_t		 n_ssid[IEEE80211_NWID_LEN];
	uint8_t		 n_channel;
	int8_t		 n_dbm;
	uint8_t		 n_rsn;		/* 1 WPA1, 2 WPA2, 4 WPA3 only */
	uint8_t		 n_privacy;
	uint8_t		 n_pad;
	uint16_t	 n_intval;
};

/* Called from Rust. */
int	freetnu_wlan_state(struct freetnu_if *, struct freetnu_wlan_node *);
int	freetnu_wlan_nodes(struct freetnu_if *, struct freetnu_wlan_node *,
	    int);
void	freetnu_wlan_join(struct freetnu_if *, const uint8_t *, size_t,
	    const uint8_t *);
void	freetnu_wlan_leave(struct freetnu_if *);
int	freetnu_wlan_count(struct freetnu_if *, int, const char **,
	    uint32_t *);
int	freetnu_wlan_scan(struct freetnu_if *);

int
freetnu_wlan_is(struct ifnet *ifp)
{
	/* ieee80211_ifattach() sets it before if_attach() is through */
	return (ifp->if_output == ieee80211_output);
}

/* Should the radio be on? */
int
freetnu_wlan_wanted(struct freetnu_if *fi)
{
	return (fi->fi_ssid_len != 0 || getuptime() < fi->fi_scan_until);
}

/*
 * The signal in dBm. Some drivers report it (as a positive number, or as
 * the low byte of a negative one), others a value up to ic_max_rssi whose
 * unit is theirs: those are spread over what a receiver can hear.
 */
static int
freetnu_wlan_dbm(struct ieee80211com *ic, const struct ieee80211_node *ni)
{
	int rssi = (*ic->ic_node_getrssi)(ic, ni) & 0xff;

	if (ic->ic_max_rssi != 0)
		return (-95 + MIN(rssi, ic->ic_max_rssi) * 60 /
		    ic->ic_max_rssi);
	return (rssi < 128 ? -rssi : rssi - 256);
}

static void
freetnu_wlan_node(struct ieee80211com *ic, const struct ieee80211_node *ni,
    struct freetnu_wlan_node *n)
{
	memset(n, 0, sizeof(*n));
	memcpy(n->n_bssid, ni->ni_bssid, sizeof(n->n_bssid));
	n->n_ssid_len = MIN(ni->ni_esslen, sizeof(n->n_ssid));
	memcpy(n->n_ssid, ni->ni_essid, n->n_ssid_len);
	if (ni->ni_chan != NULL && ni->ni_chan != IEEE80211_CHAN_ANYC)
		n->n_channel = ieee80211_chan2ieee(ic, ni->ni_chan);
	n->n_dbm = freetnu_wlan_dbm(ic, ni);
	n->n_privacy = (ni->ni_capinfo & IEEE80211_CAPINFO_PRIVACY) != 0;
	n->n_intval = ni->ni_intval;
	if (ni->ni_rsnprotos & IEEE80211_PROTO_WPA)
		n->n_rsn |= 1;
	if (ni->ni_rsnprotos & IEEE80211_PROTO_RSN) {
		if (ni->ni_rsnakms == IEEE80211_AKM_SAE)
			n->n_rsn |= 4;
		else
			n->n_rsn |= 2;
	}
}

/* Where the station is; `n` describes the network it is in or joining. */
int
freetnu_wlan_state(struct freetnu_if *fi, struct freetnu_wlan_node *n)
{
	struct ieee80211com *ic = (void *)fi->fi_ifp;

	memset(n, 0, sizeof(*n));
	if (fi->fi_dead || !ISSET(fi->fi_ifp->if_flags, IFF_RUNNING) ||
	    ic->ic_bss == NULL)
		return (IEEE80211_S_INIT);
	if (ic->ic_state >= IEEE80211_S_AUTH)
		freetnu_wlan_node(ic, ic->ic_bss, n);
	/* associated, but the keys are not agreed on yet: 5 */
	if (ic->ic_state == IEEE80211_S_RUN &&
	    !LINK_STATE_IS_UP(fi->fi_ifp->if_link_state))
		return (IEEE80211_S_RUN + 1);
	return (ic->ic_state);
}

int
freetnu_wlan_nodes(struct freetnu_if *fi, struct freetnu_wlan_node *n, int max)
{
	struct ieee80211com *ic = (void *)fi->fi_ifp;
	struct ieee80211_node *ni;
	int count = 0;

	if (fi->fi_dead)
		return (0);
	RBT_FOREACH(ni, ieee80211_tree, &ic->ic_tree) {
		if (count == max)
			break;
		/* not a network: a neighbour seen without a beacon */
		if (ni->ni_intval == 0 || ni->ni_chan == IEEE80211_CHAN_ANYC)
			continue;
		freetnu_wlan_node(ic, ni, &n[count++]);
	}
	return (count);
}

/*
 * What net80211 counted, one at a time: `i` from 0 until -1 comes back. The
 * reason why frames are dropped or a network is refused is in here.
 */
int
freetnu_wlan_count(struct freetnu_if *fi, int i, const char **name,
    uint32_t *value)
{
	struct ieee80211com *ic = (void *)fi->fi_ifp;
#define S(f)	{ #f, offsetof(struct ieee80211_stats, is_ ## f) }
	static const struct { const char *name; size_t off; } s[] = {
		S(rx_dup), S(rx_wrongbss), S(rx_wrongdir), S(rx_notassoc),
		S(rx_nowep), S(rx_unencrypted), S(rx_wepfail), S(rx_decap),
		S(rx_elem_missing), S(rx_elem_toosmall), S(rx_badchan),
		S(rx_chanmismatch), S(rx_ssidmismatch), S(rx_auth_fail),
		S(rx_assoc_norate), S(rx_assoc_badrsnie), S(rx_deauth),
		S(rx_disassoc), S(rx_unauth), S(rx_nombuf), S(tx_nombuf),
		S(tx_nonode), S(tx_noauth), S(node_timeout),
		S(rx_eapol_key), S(rx_eapol_replay), S(rx_eapol_badmic),
		S(ccmp_replays), S(ccmp_dec_errs), S(cmac_replays),
		S(cmac_icv_errs), S(pbac_errs), S(ht_nego_no_mandatory_mcs),
		S(ht_nego_no_basic_mcs), S(ht_nego_bad_crypto),
		S(ht_rx_ba_agreements), S(ht_tx_ba_agreements),
		S(ht_rx_ba_frame_lost), S(ht_rx_ba_timeout),
	};
#undef S

	if (i < 0 || i >= nitems(s))
		return (-1);
	*name = s[i].name;
	*value = *(uint32_t *)((char *)&ic->ic_stats + s[i].off);
	return (0);
}

/* `psk`: 32 bytes, or NULL for an open network. */
void
freetnu_wlan_join(struct freetnu_if *fi, const uint8_t *ssid, size_t len,
    const uint8_t *psk)
{
	if (fi->fi_dead || len > sizeof(fi->fi_ssid))
		return;
	memset(fi->fi_ssid, 0, sizeof(fi->fi_ssid));
	memcpy(fi->fi_ssid, ssid, len);
	fi->fi_ssid_len = len;
	explicit_bzero(fi->fi_psk, sizeof(fi->fi_psk));
	fi->fi_has_psk = psk != NULL;
	if (psk != NULL)
		memcpy(fi->fi_psk, psk, sizeof(fi->fi_psk));
	fi->fi_wlan_changed = 1;
	fi->fi_tries = 0;
	task_add(systq, &fi->fi_task);
}

void
freetnu_wlan_leave(struct freetnu_if *fi)
{
	fi->fi_scan_until = 0;
	freetnu_wlan_join(fi, NULL, 0, NULL);
}

int
freetnu_wlan_scan(struct freetnu_if *fi)
{
	if (fi->fi_dead)
		return (ENXIO);
	fi->fi_scan_until = getuptime() + FREETNU_SCAN_TIME;
	fi->fi_scan_asked = 1;
	fi->fi_tries = 0;
	task_add(systq, &fi->fi_task);
	return (0);
}

/*
 * In freetnu_if_task(), before the interface goes up or down: the network
 * and its key. Drivers read these when they start, so the interface is
 * down while they change (the caller brings it up again).
 */
void
freetnu_wlan_configure(struct freetnu_if *fi)
{
	struct ifnet *ifp = fi->fi_ifp;
	struct ieee80211com *ic = (void *)ifp;
	struct ieee80211_wpapsk psk;
	struct ieee80211_wpaparams wpa;
	struct ifreq ifr;
	int left;

	if (fi->fi_scan_until != 0) {
		left = fi->fi_scan_until - getuptime();
		if (left > 0)		/* look again when the time is up */
			timeout_add_sec(&fi->fi_retry, left + 1);
		else
			fi->fi_scan_until = 0;
	}

	if (fi->fi_scan_asked) {
		fi->fi_scan_asked = 0;
		/* associated: look around without leaving the network */
		if (ISSET(ifp->if_flags, IFF_RUNNING) &&
		    ic->ic_state == IEEE80211_S_RUN)
			ieee80211_begin_bgscan(ifp);
	}

	/* `wlandebug`: why each network is taken or passed over, and frames */
	if (freetnu_option("wlandebug"))
		ifp->if_flags |= IFF_DEBUG;

	if (!fi->fi_wlan_changed)
		return;
	fi->fi_wlan_changed = 0;

	if (ISSET(ifp->if_flags, IFF_UP)) {
		memset(&ifr, 0, sizeof(ifr));
		strlcpy(ifr.ifr_name, ifp->if_xname, sizeof(ifr.ifr_name));
		ifr.ifr_flags = ifp->if_flags & ~IFF_UP;
		(void)ifioctl(NULL, SIOCSIFFLAGS, (caddr_t)&ifr, curproc);
	}

	if (ISSET(ifp->if_flags, IFF_DEBUG))
		printf("%s: network of %d letters, %s key\n", ifp->if_xname,
		    fi->fi_ssid_len, fi->fi_has_psk ? "with a" : "no");

	/* as SIOCS80211NWID */
	memset(ic->ic_des_essid, 0, sizeof(ic->ic_des_essid));
	memcpy(ic->ic_des_essid, fi->fi_ssid, fi->fi_ssid_len);
	ic->ic_des_esslen = fi->fi_ssid_len;
	ic->ic_flags &= ~IEEE80211_F_AUTO_JOIN;
	ieee80211_disable_rsn(ic);
	ieee80211_disable_wep(ic);

	if (fi->fi_ssid_len == 0 || !fi->fi_has_psk)
		return;

	memset(&psk, 0, sizeof(psk));
	psk.i_enabled = 1;
	memcpy(psk.i_psk, fi->fi_psk, sizeof(psk.i_psk));
	(void)ieee80211_ioctl(ifp, SIOCS80211WPAPSK, (caddr_t)&psk);
	explicit_bzero(&psk, sizeof(psk));

	/*
	 * WPA2 with AES. WPA1 and TKIP are broken and stay off, WEP too;
	 * WPA3 needs a password element that is not computed here.
	 */
	memset(&wpa, 0, sizeof(wpa));
	wpa.i_enabled = 1;
	wpa.i_protos = IEEE80211_WPA_PROTO_WPA2;
	wpa.i_akms = IEEE80211_WPA_AKM_PSK;
	if (ic->ic_caps & IEEE80211_C_MFP)
		wpa.i_akms |= IEEE80211_WPA_AKM_SHA256_PSK;
	if (ieee80211_ioctl(ifp, SIOCS80211WPAPARMS, (caddr_t)&wpa) == ENODEV)
		printf("%s: this card cannot do WPA2\n", ifp->if_xname);
}
