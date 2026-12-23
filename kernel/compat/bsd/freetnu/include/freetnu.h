/*
 * What the FreeTNU kernel (Rust, kernel/src/compat/bsd.rs) gives the
 * OpenBSD code, and what the glue in this directory gives the FreeTNU
 * kernel. Only the files in freetnu/ include this; OpenBSD's own files see
 * OpenBSD's interfaces and nothing else.
 */
#ifndef _FREETNU_H_
#define _FREETNU_H_

#include <sys/types.h>

/* ---- implemented in Rust ---- */

/* messages */
void	freetnu_log(const char *, size_t);
void	freetnu_panic(const char *) __dead;

/* memory */
void	*freetnu_alloc(size_t size, size_t align);
void	freetnu_free(void *, size_t size, size_t align);
void	*freetnu_low_alloc(size_t pages, size_t align_pages);
void	freetnu_low_free(void *, size_t pages);
void	freetnu_low_stats(size_t *total, size_t *used);
uint64_t freetnu_vtophys(const void *);
void	*freetnu_phystov(uint64_t);
void	*freetnu_map_device(uint64_t pa, uint64_t size, int wc);
int	freetnu_copyin(uint64_t uaddr, void *kaddr, size_t);
int	freetnu_copyout(const void *kaddr, uint64_t uaddr, size_t);

/*
 * Kernel address space without memory, and pages in it (caching: 0 normal,
 * 1 write-combining, 2 none); memory in contiguous runs, anywhere
 */
uint64_t freetnu_kva_alloc(size_t pages);
void	freetnu_kva_free(uint64_t va, size_t pages);
int	freetnu_kva_map(uint64_t va, uint64_t pa, int write, int cache);
void	freetnu_kva_unmap(uint64_t va, size_t len);
uint64_t freetnu_contig_alloc(size_t pages, size_t align_pages, uint64_t high);
int	freetnu_contig_free(uint64_t pa, size_t pages);

/* time */
uint64_t freetnu_uptime_us(void);
uint64_t freetnu_time_us(void);
void	freetnu_delay(uint32_t us);
void	freetnu_random(void *, size_t);
int	freetnu_machine(int, char *, size_t);
void	freetnu_set_hardclock(void (*)(void));

/* tasks */
void	*freetnu_curproc_alloc(size_t);
uint32_t freetnu_curpid(void);
void	freetnu_curname(char *, size_t);
int	freetnu_cpu(void);
int	freetnu_can_sleep(void);
int	freetnu_in_interrupt(void);
#define FREETNU_WOKEN		0
#define FREETNU_TIMEOUT		1
#define FREETNU_INTERRUPTED	2
int	freetnu_ksleep(const volatile void *chan, uint64_t timeout_ms, int intr);
void	freetnu_kwakeup(const volatile void *chan, int one);
void	freetnu_yield(void);
void	freetnu_kthread_spawn(void (*)(void *), void *, const char *name);
void	freetnu_kthread_exit(void) __dead;

/* PCI configuration space and interrupts */
uint32_t freetnu_pci_read(int bus, int dev, int func, int reg);
void	freetnu_pci_write(int bus, int dev, int func, int reg, uint32_t);
int	freetnu_pci_next_bus(int after);
int	freetnu_pci_claimed(int bus, int dev, int func);
#define FREETNU_INTR_INTX	0
#define FREETNU_INTR_MSI	1
#define FREETNU_INTR_MSIX	2
#define FREETNU_CAP_INTX	1
#define FREETNU_CAP_MSI		2
#define FREETNU_CAP_MSIX	4
uint32_t freetnu_intr_caps(int bus, int dev, int func);
uint64_t freetnu_intr_establish(int bus, int dev, int func, int kind, int entry,
	    int (*)(void *), void *, const char *name);
void	freetnu_intr_disestablish(uint64_t);
int	freetnu_intr_line(int bus, int dev, int func);

/* firmware */
int	freetnu_option(const char *);		/* on the boot command line? */
int	freetnu_firmware(const char *name, unsigned char **, size_t *);

/* exported symbols */
void	*freetnu_ksym_lookup(const char *);

/* ---- implemented in the glue, called by Rust ---- */

void	freetnu_bsd_init(void);		/* boot: autoconf */
void	freetnu_bsd_start(void);	/* first thread: the rest */

/* ---- between the glue files ---- */

struct proc;
void	freetnu_softintr_run(void);
void	freetnu_cpu_init(void);
void	freetnu_clock_init(void);
void	freetnu_kthread_run_deferred(void);
int	freetnu_intr_enter(int level);
void	freetnu_intr_leave(int old);

/*
 * A device driver that comes in an image (.kmod): what config(8) would have
 * put into cfdata[], with the name of the driver it attaches to.
 */
#ifdef _SYS_DEVICE_H_
struct freetnu_cfimage {
	struct cfdata		cf;
	const char		*parent;
	struct freetnu_cfimage	*next;
};
void	freetnu_config_image(struct freetnu_cfimage *);
int	freetnu_pci_probe_class(int class);
#endif

#endif /* _FREETNU_H_ */
