/*
 * Sleeping and waking for the OpenBSD code: tsleep(9), msleep(9),
 * rwsleep(9), wakeup(9), sleep_setup()/sleep_finish(), on FreeTNU's
 * ksleep/kwakeup (kernel/src/kthread.rs).
 *
 * refcnt_*() and cond_*() below are OpenBSD's own, from kern/kern_synch.c
 * (which cannot be used as a whole: the rest of it is OpenBSD's scheduler),
 * unchanged but for tracing:
 *
 * Copyright (c) 1982, 1986, 1990, 1991, 1993
 *	The Regents of the University of California.  All rights reserved.
 * (c) UNIX System Laboratories, Inc.
 * All or some portions of this file are derived from material licensed
 * to the University of California by American Telephone and Telegraph
 * Co. or Unix System Laboratories, Inc. and are reproduced herein with
 * the permission of UNIX System Laboratories, Inc.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions
 * are met:
 * 1. Redistributions of source code must retain the above copyright
 *    notice, this list of conditions and the following disclaimer.
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 * 3. Neither the name of the University nor the names of its contributors
 *    may be used to endorse or promote products derived from this software
 *    without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE REGENTS AND CONTRIBUTORS ``AS IS'' AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED.  IN NO EVENT SHALL THE REGENTS OR CONTRIBUTORS BE LIABLE
 * FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
 * DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
 * OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
 * HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
 * LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
 * OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
 * SUCH DAMAGE.
 *
 *	@(#)kern_synch.c	8.6 (Berkeley) 1/21/94
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/atomic.h>
#include <sys/kernel.h>
#include <sys/mutex.h>
#include <sys/proc.h>
#include <sys/refcnt.h>
#include <sys/rwlock.h>

#include <machine/intr.h>

#include <freetnu.h>

int	nowake;			/* a channel nobody wakes: sleep for a time */
int	safepri = IPL_NONE;

/*
 * The task between sleep_setup() and sleep_finish(). Nothing else runs in
 * between (no preemption in the kernel, one lock), but the task itself may
 * cause its own wake-up there: msleep() releases a mutex, which lowers the
 * interrupt priority level, which runs a pending timeout that calls
 * wakeup(). That wake-up must count.
 */
static struct proc *setup_proc;
static int	setup_woken;

void
sleep_setup(const volatile void *ident, int prio, const char *wmesg)
{
	struct proc *p = curproc;

#ifdef DIAGNOSTIC
	if (p->p_wchan != NULL && panicstr == NULL)
		panic("sleep_setup: \"%s\" while set up for \"%s\"", wmesg,
		    p->p_wmesg);
#endif
	p->p_wchan = ident;
	p->p_wmesg = wmesg;
	p->p_slppri = prio & PRIMASK;
	if (prio & PCATCH)
		atomic_setbits_int(&p->p_flag, P_SINTR);
	else
		atomic_clearbits_int(&p->p_flag, P_SINTR);
	setup_proc = p;
	setup_woken = 0;
}

int
sleep_finish(uint64_t nsecs, int do_sleep)
{
	struct proc *p = curproc;
	const volatile void *ident = p->p_wchan;
	int catch = (p->p_flag & P_SINTR) != 0;
	int woken = setup_woken;
	uint64_t ms;
	int s, r;

	p->p_wchan = NULL;
	p->p_wmesg = NULL;
	atomic_clearbits_int(&p->p_flag, P_SINTR);
	setup_proc = NULL;

	if (!do_sleep || woken)
		return (0);
	/*
	 * During autoconfiguration and after a panic nothing can sleep;
	 * callers that wait for hardware poll it with delay() then.
	 */
	if (cold || panicstr != NULL)
		return (0);

	if (nsecs == INFSLP)
		ms = 0;
	else
		ms = MAX(1, (nsecs + 999999) / 1000000);

	/* the level is this task's, not that of whoever runs meanwhile */
	s = curcpu()->ci_ilevel;
	curcpu()->ci_ilevel = IPL_NONE;
	r = freetnu_ksleep(ident, ms, catch);
	curcpu()->ci_ilevel = s;

	switch (r) {
	case FREETNU_TIMEOUT:
		return (EWOULDBLOCK);
	case FREETNU_INTERRUPTED:
		return (EINTR);
	default:
		return (0);
	}
}

int
tsleep_nsec(const volatile void *ident, int priority, const char *wmesg,
    uint64_t nsecs)
{
	sleep_setup(ident, priority, wmesg);
	return (sleep_finish(nsecs, 1));
}

int
tsleep(const volatile void *ident, int priority, const char *wmesg, int timo)
{
	return (tsleep_nsec(ident, priority, wmesg,
	    timo == 0 ? INFSLP : (uint64_t)timo * tick_nsec));
}

int
msleep_nsec(const volatile void *ident, struct mutex *mtx, int priority,
    const char *wmesg, uint64_t nsecs)
{
	int error;

	sleep_setup(ident, priority, wmesg);
	mtx_leave(mtx);
	error = sleep_finish(nsecs, 1);
	if ((priority & PNORELOCK) == 0)
		mtx_enter(mtx);
	return (error);
}

int
msleep(const volatile void *ident, struct mutex *mtx, int priority,
    const char *wmesg, int timo)
{
	return (msleep_nsec(ident, mtx, priority, wmesg,
	    timo == 0 ? INFSLP : (uint64_t)timo * tick_nsec));
}

int
rwsleep_nsec(const volatile void *ident, struct rwlock *rwl, int priority,
    const char *wmesg, uint64_t nsecs)
{
	int error, status;

	status = rw_status(rwl);
	sleep_setup(ident, priority, wmesg);
	rw_exit(rwl);
	error = sleep_finish(nsecs, 1);
	if ((priority & PNORELOCK) == 0)
		rw_enter(rwl, status);
	return (error);
}

int
rwsleep(const volatile void *ident, struct rwlock *rwl, int priority,
    const char *wmesg, int timo)
{
	return (rwsleep_nsec(ident, rwl, priority, wmesg,
	    timo == 0 ? INFSLP : (uint64_t)timo * tick_nsec));
}

void
wakeup_n(const volatile void *ident, int n)
{
	if (setup_proc != NULL && setup_proc->p_wchan == ident) {
		setup_woken = 1;
		if (n == 1)
			return;
	}
	if (n == 1)
		freetnu_kwakeup(ident, 1);
	else
		freetnu_kwakeup(ident, 0);
}

void
wakeup(const volatile void *chan)
{
	wakeup_n(chan, -1);
}

/*
 * The scheduler interface that Linux code in OpenBSD's tree uses: a task
 * sleeps on its own struct proc, and is woken by it.
 */
struct mutex sched_lock = MUTEX_INITIALIZER(IPL_SCHED);

/* The current task will not sleep after all. */
void
unsleep(struct proc *p)
{
	p->p_wchan = NULL;
	p->p_wmesg = NULL;
	if (setup_proc == p)
		setup_proc = NULL;
}

int
wakeup_proc(struct proc *p)
{
	const volatile void *ident = p->p_wchan;

	if (setup_proc == p) {
		setup_woken = 1;
		return (1);
	}
	/* asleep: sleep_finish() took p_wchan down, the channel is the task */
	wakeup(ident != NULL ? ident : p);
	return (1);
}

void
yield(void)
{
	int s;

	if (cold || !freetnu_can_sleep())
		return;
	s = curcpu()->ci_ilevel;
	curcpu()->ci_ilevel = IPL_NONE;
	freetnu_yield();
	curcpu()->ci_ilevel = s;
}

void
assertwaitok(void)
{
	if (cold || panicstr != NULL)
		return;
	if (!freetnu_can_sleep())
		panic("assertwaitok: sleeping is not possible here "
		    "(interrupt handler or timeout)");
}

/* ---- from OpenBSD's kern/kern_synch.c ---- */

void
refcnt_init(struct refcnt *r)
{
	refcnt_init_trace(r, 0);
}

void
refcnt_init_trace(struct refcnt *r, int trace)
{
	r->r_traceidx = trace;
	atomic_store_int(&r->r_refs, 1);
}

void
refcnt_take(struct refcnt *r)
{
	u_int refs;

	refs = atomic_inc_int_nv(&r->r_refs);
	KASSERT(refs > 1);
	(void)refs;
}

int
refcnt_rele(struct refcnt *r)
{
	u_int refs;

	membar_exit_before_atomic();
	refs = atomic_dec_int_nv(&r->r_refs);
	KASSERT(refs != ~0);
	if (refs == 0) {
		membar_enter_after_atomic();
		return (1);
	}
	return (0);
}

void
refcnt_rele_wake(struct refcnt *r)
{
	if (refcnt_rele(r))
		wakeup_one(r);
}

void
refcnt_finalize(struct refcnt *r, const char *wmesg)
{
	u_int refs;

	membar_exit_before_atomic();
	refs = atomic_dec_int_nv(&r->r_refs);
	KASSERT(refs != ~0);
	while (refs) {
		sleep_setup(r, PWAIT, wmesg);
		refs = atomic_load_int(&r->r_refs);
		sleep_finish(INFSLP, refs);
	}
	/* Order subsequent loads and stores after refs == 0 load. */
	membar_sync();
}

unsigned int
refcnt_read(const struct refcnt *r)
{
	u_int refs;

	refs = atomic_load_int(&r->r_refs);
	return (refs);
}

void
cond_init(struct cond *c)
{
	atomic_store_int(&c->c_wait, 1);
}

void
cond_signal_handler(void *arg)
{
	struct cond *c = arg;

	atomic_store_int(&c->c_wait, 0);
	wakeup_one(c);
}

void
cond_wait(struct cond *c, const char *wmesg)
{
	unsigned int wait;

	wait = atomic_load_int(&c->c_wait);
	while (wait) {
		sleep_setup(c, PWAIT, wmesg);
		wait = atomic_load_int(&c->c_wait);
		sleep_finish(INFSLP, wait);
	}
}
