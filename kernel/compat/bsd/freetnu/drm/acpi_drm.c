/*
 * ACPI for the graphics drivers: the tables themselves (amdgpu finds the
 * video BIOS of laptops in one, i915 the state of the machine), and for now
 * no methods: a driver that asks for one is told that the machine has none,
 * which is what it hears on machines without ACPI. What only methods can do
 * (turning a second GPU off, AMD's power hints) is not available.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/malloc.h>

#include <dev/pci/pcivar.h>
#include <dev/acpi/acpireg.h>
#include <dev/acpi/acpivar.h>
#include <dev/acpi/acpidev.h>
#include <dev/acpi/amltypes.h>
#include <dev/acpi/dsdt.h>

#include <freetnu.h>
#include "gfx.h"

static struct acpi_softc acpi_store;
struct acpi_softc *acpi_softc;

void
freetnu_acpi_drm_init(void)
{
	struct acpi_softc *sc = &acpi_store;
	const struct acpi_table_header *t;
	struct acpi_q *q;
	int i;

	if (acpi_softc != NULL)
		return;
	SIMPLEQ_INIT(&sc->sc_tables);
	for (i = 0; (t = (const void *)freetnu_gfx_acpi_table(i)) != NULL;
	    i++) {
		q = malloc(sizeof(*q), M_DEVBUF, M_WAITOK | M_ZERO);
		q->q_id = i;
		q->q_table = (void *)t;
		SIMPLEQ_INSERT_TAIL(&sc->sc_tables, q, q_next);
		if (memcmp(t->signature, FADT_SIG, 4) == 0 &&
		    sc->sc_fadt == NULL) {
			/* drivers copy a whole one; older tables are short */
			sc->sc_fadt = malloc(sizeof(struct acpi_fadt),
			    M_DEVBUF, M_WAITOK | M_ZERO);
			memcpy(sc->sc_fadt, t,
			    MIN(t->length, sizeof(struct acpi_fadt)));
		}
	}
	sc->sc_state = ACPI_STATE_S0;
	if (sc->sc_fadt != NULL)
		acpi_softc = sc;
}

struct aml_node *
acpi_find_pci(pci_chipset_tag_t pc, pcitag_t tag)
{
	return (NULL);
}

struct aml_node *
aml_searchname(struct aml_node *root, const void *name)
{
	return (NULL);
}

const char *
aml_nodename(struct aml_node *node)
{
	return ("");
}

int
aml_evalnode(struct acpi_softc *sc, struct aml_node *node, int argc,
    struct aml_value *argv, struct aml_value *res)
{
	if (res != NULL)
		memset(res, 0, sizeof(*res));
	return (ENOENT);
}

void
aml_freevalue(struct aml_value *val)
{
}

void
aml_register_notify(struct aml_node *node, const char *pnpid,
    int (*proc)(struct aml_node *, int, void *), void *arg, int poll)
{
}
