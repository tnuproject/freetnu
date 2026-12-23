/*
 * Start of the OpenBSD part of the FreeTNU kernel: what OpenBSD's main()
 * and cpu_configure() do for the subsystems that are used here, the console
 * and panic ends of kern/subr_prf.c, and the variables the rest of
 * OpenBSD's kernel would define.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <sys/kernel.h>
#include <sys/kthread.h>
#include <sys/malloc.h>
#include <sys/mbuf.h>
#include <sys/msgbuf.h>
#include <sys/percpu.h>
#include <sys/pool.h>
#include <sys/proc.h>
#include <sys/reboot.h>
#include <sys/smr.h>
#include <sys/socket.h>
#include <sys/task.h>
#include <sys/timeout.h>
#include <sys/tty.h>
#include <sys/softintr.h>
#include <sys/sysctl.h>

#include <uvm/uvmexp.h>

#include <net/if.h>

#include <machine/cpu.h>
#include <machine/cpufunc.h>
#include <machine/specialreg.h>
#include <machine/isa_machdep.h>
#include <dev/isa/isareg.h>

#include <freetnu.h>

/* as in OpenBSD's main(), which is where these are declared */
void	percpu_init(void);
void	taskq_init(void);
void	timeout_proc_init(void);
void	softnet_init(void);
void	softnet_percpu(void);
void	freetnu_uvm_init(void);
void	dma_alloc_init(void);
void	freetnu_wlsim_attach(void);

/* autoconfiguration is running: nothing may sleep, delay() instead */
int	cold = 1;
int	boothowto;
int	db_active;
int	ncpus = 1;		/* see machine/cpu.h */
int	ncpusfound = 1;
char	*hw_vendor, *hw_prod, *hw_ver;
struct vnode *rootvp;
int cpu_ecxfeature;	/* CPUID 1, ecx */
int cpuspeed;		/* MHz, nominal */
struct uvmexp uvmexp;

/* ---- the console of kern/subr_prf.c: lines for the kernel log ---- */

struct tty *constty;
int	msgbufmapped;
struct msgbuf *msgbufp;
int	log_open;

static char	cn_line[256];
static size_t	cn_len;

void
cnputc(int c)
{
	if (c == '\r')
		return;
	if (c != '\n')
		cn_line[cn_len++] = c;
	if (c == '\n' || cn_len == sizeof(cn_line)) {
		freetnu_log(cn_line, cn_len);
		cn_len = 0;
	}
}

void
msgbuf_putchar(struct msgbuf *mbp, const char c)
{
}

void
logwakeup(void)
{
}

int
tputchar(int c, struct tty *tp)
{
	return (-1);
}

/*
 * The end of panic(9): OpenBSD would sync, dump and reboot; here the
 * formatted message goes to the kernel's own panic, which stops the other
 * CPUs, prints the call trace and shows the panic screen.
 */
__dead void
reboot(int howto)
{
	if (cn_len != 0)
		cnputc('\n');
	freetnu_panic(panicstr != NULL ? panicstr : "reboot() called");
}

/* ---- sysctl: there is no sysctl(2) to answer ---- */

int
sysctl_int(void *oldp, size_t *oldlenp, void *newp, size_t newlen, int *valp)
{
	return (EOPNOTSUPP);
}

int
sysctl_rdint(void *oldp, size_t *oldlenp, void *newp, int val)
{
	return (EOPNOTSUPP);
}

int
sysctl_rdquad(void *oldp, size_t *oldlenp, void *newp, int64_t val)
{
	return (EOPNOTSUPP);
}

int
sysctl_rdstring(void *oldp, size_t *oldlenp, void *newp, const char *str)
{
	return (EOPNOTSUPP);
}

int
sysctl_rdstruct(void *oldp, size_t *oldlenp, void *newp, const void *sp,
    size_t len)
{
	return (EOPNOTSUPP);
}

/* ---- user memory ---- */

int
copyin(const void *uaddr, void *kaddr, size_t len)
{
	return (freetnu_copyin((uint64_t)uaddr, kaddr, len));
}

int
copyout(const void *kaddr, void *uaddr, size_t len)
{
	return (freetnu_copyout(kaddr, (uint64_t)uaddr, len));
}

/* ---- random numbers: the kernel's generator ---- */

u_int32_t
arc4random(void)
{
	u_int32_t v;

	freetnu_random(&v, sizeof(v));
	return (v);
}

void
arc4random_buf(void *buf, size_t n)
{
	freetnu_random(buf, n);
}

u_int32_t
arc4random_uniform(u_int32_t upper_bound)
{
	u_int32_t r, min;

	if (upper_bound < 2)
		return (0);
	/* 2**32 % x == (2**32 - x) % x: reject the values that would bias */
	min = -upper_bound % upper_bound;
	do {
		r = arc4random();
	} while (r < min);
	return (r % upper_bound);
}

/* ---- autoconf ---- */

void
device_register(struct device *dev, void *aux)
{
}

/* What the firmware calls this machine. */
static void
freetnu_machine_init(void)
{
	static char names[3][65];
	char **to[] = { &hw_vendor, &hw_prod, &hw_ver };
	int i;

	for (i = 0; i < 3; i++)
		if (freetnu_machine(i, names[i], sizeof(names[i])))
			*to[i] = names[i];
}

/*
 * Boot, on the boot stack, before there are tasks: set the subsystems up
 * and attach the devices, as OpenBSD does at this point (cold: no sleeping,
 * no interrupts; drivers poll and delay()).
 */
void
freetnu_bsd_init(void)
{
	freetnu_cpu_init();
	freetnu_uvm_init();
	x86_bus_space_init();
	/* the video BIOS and what else a PC has from 640 KiB to 1 MiB */
	atdevbase = (u_long)freetnu_map_device(IOM_BEGIN,
	    IOM_END - IOM_BEGIN, 0);
	freetnu_clock_init();
	freetnu_machine_init();
	dma_alloc_init();
	softintr_init();
	timeout_startup();
	percpu_init();
	smr_startup();
	mbinit();
	mbcpuinit();
	taskq_init();
	timeout_proc_init();
	ifinit();
	softnet_init();
	kthread_create_deferred((void (*)(void *))smr_startup_thread, NULL);

	if (config_rootfound("mainbus", NULL) == NULL)
		panic("no mainbus");
	/* one softnet thread is enough for the one CPU the code sees */
	softnet_percpu();
	cold = 0;
}

/*
 * The first thread: everything that needs threads, sleeping or files. The
 * threads asked for during boot start here (task queues, softclock), then
 * the hooks of drivers that wait for the root filesystem (firmware).
 */
void
freetnu_bsd_start(void)
{
	uint32_t regs[4];

	freetnu_kthread_run_deferred();
	config_process_deferred_mountroot();
	/*
	 * The root file system is there: the hooks of devices that are
	 * found later (USB) run at once. Nothing looks at the vnode.
	 */
	rootvp = (struct vnode *)&rootvp;
	CPUID(1, regs[0], regs[1], cpu_ecxfeature, regs[3]);
	cpuspeed = 2000;
	CPUID(0, regs[0], regs[1], regs[2], regs[3]);
	if (regs[0] >= 0x16) {
		CPUID(0x16, regs[0], regs[1], regs[2], regs[3]);
		if ((regs[0] & 0xffff) != 0)
			cpuspeed = regs[0] & 0xffff;
	}
	freetnu_wlsim_attach();
	freetnu_kthread_exit();
}
