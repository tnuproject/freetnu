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

#include <freetnu.h>

struct cpu_info freetnu_cpu_info;
struct cpu_info *cpu_info_list = &freetnu_cpu_info;

static u_int	si_pending;	/* soft interrupt levels waiting to run */
static int	si_running;

void
freetnu_cpu_init(void)
{
	struct cpu_info *ci = &freetnu_cpu_info;

	ci->ci_self = ci;
	ci->ci_cpuid = 0;
	ci->ci_flags = CPUF_PRESENT | CPUF_RUNNING | CPUF_PRIMARY;
	ci->ci_ilevel = IPL_NONE;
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
