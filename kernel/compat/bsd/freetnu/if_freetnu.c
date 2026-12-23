/*
 * Between OpenBSD's interface layer and FreeTNU's network stack
 * (kernel/src/drivers/net/bsd.rs).
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mbuf.h>
#include <sys/socket.h>

#include <net/if.h>
#include <net/if_var.h>

#include <netinet/in.h>
#include <netinet/if_ether.h>

#include <freetnu.h>

void	freetnu_ether_ifattach(struct ifnet *);
void	freetnu_ether_ifdetach(struct ifnet *);
void	freetnu_if_changed(struct ifnet *);
void	freetnu_if_input_done(void);

long	nmbclust = 16384;	/* clusters: 32 MiB of 2k ones at most */

static void
freetnu_ether_input(struct ifnet *ifp, struct mbuf *m, struct netstack *ns)
{
	m_freem(m);
}

void
freetnu_ether_ifattach(struct ifnet *ifp)
{
	ifp->if_input = freetnu_ether_input;
}

void
freetnu_ether_ifdetach(struct ifnet *ifp)
{
}

void
freetnu_if_changed(struct ifnet *ifp)
{
}

void
freetnu_if_input_done(void)
{
}
