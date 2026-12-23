/*
 * What if_freetnu.c keeps about each interface, shared with if_wlan.c.
 */
#ifndef _FREETNU_IF_FREETNU_H_
#define _FREETNU_IF_FREETNU_H_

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

	/* wireless (if_wlan.c) */
	int			 fi_wlan;	/* it is a wireless one */
	int			 fi_wlan_changed; /* another network or key */
	int			 fi_scan_asked;
	time_t			 fi_scan_until;	/* radio on until, uptime */
	uint8_t			 fi_ssid[32];
	int			 fi_ssid_len;	/* 0: no network wanted */
	int			 fi_has_psk;
	uint8_t			 fi_psk[32];
};

int	freetnu_wlan_is(struct ifnet *);
int	freetnu_wlan_wanted(struct freetnu_if *);
void	freetnu_wlan_configure(struct freetnu_if *);

#endif
