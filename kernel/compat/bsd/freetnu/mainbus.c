/*
 * The root of the device tree. On OpenBSD/amd64 mainbus finds the CPUs,
 * ACPI and the PCI host bridges; the Rust kernel has done all of that, so
 * this mainbus has one job: give every PCI bus that has devices to pci(4).
 * Bridges were set up by the firmware; their secondary buses are attached
 * here directly, not below a ppb(4).
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>

#include <machine/bus.h>

#include <dev/pci/pcivar.h>

#include <freetnu.h>

int	mainbus_match(struct device *, void *, void *);
void	mainbus_attach(struct device *, struct device *, void *);
int	mainbus_print(void *, const char *);

const struct cfattach mainbus_ca = {
	sizeof(struct device), mainbus_match, mainbus_attach
};

struct cfdriver mainbus_cd = {
	NULL, "mainbus", DV_DULL
};

int
mainbus_match(struct device *parent, void *match, void *aux)
{
	return (1);
}

void
mainbus_attach(struct device *parent, struct device *self, void *aux)
{
	struct pcibus_attach_args pba;
	int bus;

	printf("\n");

	pci_ndomains = 1;
	for (bus = freetnu_pci_next_bus(-1); bus >= 0;
	    bus = freetnu_pci_next_bus(bus)) {
		memset(&pba, 0, sizeof(pba));
		pba.pba_busname = "pci";
		pba.pba_iot = X86_BUS_SPACE_IO;
		pba.pba_memt = X86_BUS_SPACE_MEM;
		pba.pba_dmat = &pci_bus_dma_tag;
		pba.pba_domain = 0;
		pba.pba_bus = bus;
		pba.pba_flags = PCI_FLAGS_IO_ENABLED | PCI_FLAGS_MEM_ENABLED |
		    PCI_FLAGS_MSI_ENABLED;
		config_found(self, &pba, mainbus_print);
	}

	/* USB is one bus here, whatever controllers it is on (usb.c) */
	memset(&pba, 0, sizeof(pba));
	pba.pba_busname = "usb";
	pba.pba_dmat = &pci_bus_dma_tag;
	config_found(self, &pba, mainbus_print);
}

int
mainbus_print(void *aux, const char *pnp)
{
	struct pcibus_attach_args *pba = aux;

	if (pnp != NULL)
		printf("%s at %s", pba->pba_busname, pnp);
	if (strcmp(pba->pba_busname, "pci") == 0)
		printf(" bus %d", pba->pba_bus);
	return (UNCONF);
}
