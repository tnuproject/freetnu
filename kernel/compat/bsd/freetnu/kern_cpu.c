/*
 * The one CPU the OpenBSD code sees (machine/cpu.h says why one), the
 * interrupt priority level, soft interrupts, and the kernel lock.
 *
 * Interrupt priority levels do not mask anything here: FreeTNU's kernel
 * code runs with interrupts off from entry to exit, so no interrupt
 * handler can run while other kernel code does. The level is still kept,
 * because drivers assert it (splassert) and because lowering it to
 * IPL_NONE is where pending soft interrupts run.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/softintr.h>

#include <machine/cpu.h>
#include <machine/intr.h>
#include <machine/specialreg.h>

#include <freetnu.h>

struct cpu_info freetnu_cpu_info;
struct cpu_info *cpu_info_list = &freetnu_cpu_info;

static u_int	si_pending;	/* soft interrupt levels waiting to run */
static int	si_running;

/*
 * What identifycpu() finds out. The graphics drivers flush the cache a line
 * of ci_cflushsz bytes at a time: with a size of 0 they would start at
 * address 0 and never end.
 */
static void
cpu_identify(struct cpu_info *ci)
{
	u_int32_t a, b, c, d, max;

	CPUID(0, max, b, c, d);
	ci->ci_cpuid_level = max;
	ci->ci_vendor = b == 0x756e6547 ? CPUV_INTEL :	/* Genu */
	    b == 0x68747541 ? CPUV_AMD : CPUV_UNKNOWN;	/* Auth */
	CPUID(1, a, b, c, d);
	ci->ci_signature = a;
	ci->ci_family = (a >> 8) & 0x0f;
	ci->ci_model = (a >> 4) & 0x0f;
	if (ci->ci_family == 0x6 || ci->ci_family == 0xf) {
		if (ci->ci_family == 0xf)
			ci->ci_family += (a >> 20) & 0xff;
		ci->ci_model += ((a >> 16) & 0x0f) << 4;
	}
	ci->ci_feature_flags = d;
	ci->ci_cflushsz = ((b >> 8) & 0xff) * 8;
	if (ci->ci_cflushsz == 0)
		ci->ci_cflushsz = 64;
	if (max >= 7) {
		CPUID_LEAF(7, 0, a, b, c, d);
		ci->ci_feature_sefflags_ebx = b;
		ci->ci_feature_sefflags_ecx = c;
		ci->ci_feature_sefflags_edx = d;
	}
}

void
freetnu_cpu_init(void)
{
	struct cpu_info *ci = &freetnu_cpu_info;

	ci->ci_self = ci;
	ci->ci_cpuid = 0;
	ci->ci_flags = CPUF_PRESENT | CPUF_RUNNING | CPUF_PRIMARY;
	ci->ci_ilevel = IPL_NONE;
	cpu_identify(ci);
	/* as sched_init_cpu() does, for smr_call(9) */
	SIMPLEQ_INIT(&ci->ci_schedstate.spc_deferred);
}

int
splraise(int nlevel)
{
	struct cpu_info *ci = curcpu();
	int olevel = ci->ci_ilevel;

	if (nlevel > olevel)
		ci->ci_ilevel = nlevel;
	return (olevel);
}

int
spllower(int nlevel)
{
	struct cpu_info *ci = curcpu();
	int olevel = ci->ci_ilevel;

	ci->ci_ilevel = nlevel;
	if (nlevel == IPL_NONE && si_pending != 0)
		freetnu_softintr_run();
	return (olevel);
}

void
splassert_check(int wantipl, const char *func)
{
	int cpl = curcpu()->ci_ilevel;

	if (cpl < wantipl)
		splassert_fail(wantipl, cpl, func);
}

/* kern/kern_softintr.c: a soft interrupt of this level wants to run */
void
softintr(int si_level)
{
	si_pending |= 1U << si_level;
}

/*
 * Run the pending soft interrupts: when an interrupt handler or the clock
 * has returned, or when the level drops to IPL_NONE.
 */
void
freetnu_softintr_run(void)
{
	struct cpu_info *ci = curcpu();
	int i, s;

	if (si_running || ci->ci_ilevel != IPL_NONE)
		return;
	si_running = 1;
	while (si_pending != 0) {
		for (i = NSOFTINTR - 1; i >= 0; i--) {
			if ((si_pending & (1U << i)) == 0)
				continue;
			si_pending &= ~(1U << i);
			s = ci->ci_ilevel;
			ci->ci_ilevel = IPL_SOFTCLOCK;
			softintr_dispatch(i);
			ci->ci_ilevel = s;
		}
	}
	si_running = 0;
}

/* An interrupt handler established at `level` starts and ends. */
int
freetnu_intr_enter(int level)
{
	struct cpu_info *ci = curcpu();
	int s = ci->ci_ilevel;

	ci->ci_ilevel = level;
	ci->ci_idepth++;
	return (s);
}

void
freetnu_intr_leave(int s)
{
	struct cpu_info *ci = curcpu();

	ci->ci_idepth--;
	ci->ci_ilevel = s;
	if (ci->ci_idepth == 0 && s == IPL_NONE && si_pending != 0)
		freetnu_softintr_run();
}

/*
 * KERNEL_LOCK(): FreeTNU's big kernel lock is held by all kernel code, so
 * there is nothing to take.
 */
void
_kernel_lock(void)
{
}

void
_kernel_unlock(void)
{
}

int
_kernel_lock_held(void)
{
	return (1);
}

/* the scheduler is FreeTNU's: nothing to pin, nothing to wait for */
void
sched_peg_curproc(struct cpu_info *ci)
{
}

void
sched_barrier(struct cpu_info *ci)
{
}

void
intr_barrier(void *cookie)
{
	/*
	 * Wait until the handler is not running on another CPU: with the
	 * kernel lock held by us, it is not.
	 */
}
