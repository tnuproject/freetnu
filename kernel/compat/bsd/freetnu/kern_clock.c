/*
 * Time for the OpenBSD code: hz and ticks, the clock interrupt that drives
 * timeout(9), delay(9), and the clock readers of kern/kern_tc.c on
 * FreeTNU's clock.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/smr.h>
#include <sys/kernel.h>
#include <sys/time.h>
#include <sys/timeout.h>

#include <machine/cpu.h>
#include <machine/intr.h>

#include <freetnu.h>

int	hz = 100;		/* kernel/src/compat/bsd.rs: HZ */
int	tick = 1000000 / 100;
int	tick_nsec = 1000000000 / 100;
int	ticks;
volatile unsigned long jiffies;	/* Linux code in OpenBSD's tree counts these */

/*
 * jiffies is counted from the uptime, not from the interrupts: C code runs
 * with interrupts off, and Linux code waits for hardware in loops that end
 * when jiffies has reached a value. A delay(9) in the loop moves it along.
 * (ticks cannot skip: the wheels of timeout(9) turn with every one.)
 */
static void
count_jiffies(void)
{
	static uint64_t start;
	uint64_t us = freetnu_uptime_us(), n;

	if (start == 0)
		start = us;
	n = (us - start) / (1000000 / 100);
	if (n > jiffies)
		jiffies = n;
}

static void
freetnu_delay_func(int us)
{
	freetnu_delay(us);
	count_jiffies();
}

void	(*delay_func)(int) = freetnu_delay_func;

/* hz times a second, from the timer interrupt of the boot CPU */
static void
freetnu_hardclock(void)
{
	int s;

	s = freetnu_intr_enter(IPL_CLOCK);
	ticks++;
	count_jiffies();
	timeout_hardclock_update();
	freetnu_intr_leave(s);
	/*
	 * What the idle loop does in OpenBSD: hand smr_call(9)'s functions
	 * to their thread. C code runs with interrupts off, so none of it
	 * is inside a read section now.
	 */
	smr_idle();
}

void
freetnu_clock_init(void)
{
	freetnu_set_hardclock(freetnu_hardclock);
}

/* ---- time since boot ---- */

uint64_t
getnsecuptime(void)
{
	return (freetnu_uptime_us() * 1000);
}

uint64_t
nsecuptime(void)
{
	return (freetnu_uptime_us() * 1000);
}

void
nanouptime(struct timespec *ts)
{
	uint64_t us = freetnu_uptime_us();

	ts->tv_sec = us / 1000000;
	ts->tv_nsec = (us % 1000000) * 1000;
}

void
getnanouptime(struct timespec *ts)
{
	nanouptime(ts);
}

void
microuptime(struct timeval *tv)
{
	uint64_t us = freetnu_uptime_us();

	tv->tv_sec = us / 1000000;
	tv->tv_usec = us % 1000000;
}

void
getmicrouptime(struct timeval *tv)
{
	microuptime(tv);
}

time_t
getuptime(void)
{
	return (freetnu_uptime_us() / 1000000);
}

/* ---- wall clock ---- */

void
nanotime(struct timespec *ts)
{
	uint64_t us = freetnu_time_us();

	ts->tv_sec = us / 1000000;
	ts->tv_nsec = (us % 1000000) * 1000;
}

void
getnanotime(struct timespec *ts)
{
	nanotime(ts);
}

void
microtime(struct timeval *tv)
{
	uint64_t us = freetnu_time_us();

	tv->tv_sec = us / 1000000;
	tv->tv_usec = us % 1000000;
}

void
getmicrotime(struct timeval *tv)
{
	microtime(tv);
}

time_t
gettime(void)
{
	return (freetnu_time_us() / 1000000);
}

void
microboottime(struct timeval *tv)
{
	uint64_t us = freetnu_time_us() - freetnu_uptime_us();

	tv->tv_sec = us / 1000000;
	tv->tv_usec = us % 1000000;
}

void
nanoboottime(struct timespec *ts)
{
	uint64_t us = freetnu_time_us() - freetnu_uptime_us();

	ts->tv_sec = us / 1000000;
	ts->tv_nsec = (us % 1000000) * 1000;
}
