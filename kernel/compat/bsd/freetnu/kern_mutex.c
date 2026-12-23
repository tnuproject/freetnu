/*
 * mutex(9). All OpenBSD code runs under FreeTNU's big kernel lock with
 * interrupts off, and a mutex may not be held across a sleep, so a mutex
 * is never contended: taking it records the owner (drivers assert it) and
 * raises the interrupt priority level as on OpenBSD; a mutex found taken
 * is a bug (recursion, or a sleep while holding it), reported as such.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/mutex.h>

#include <machine/intr.h>

void
__mtx_init(struct mutex *mtx, int wantipl)
{
	mtx->mtx_owner = 0;
	mtx->mtx_wantipl = wantipl;
	mtx->mtx_oldipl = IPL_NONE;
}

void
mtx_enter(struct mutex *mtx)
{
	if (mtx_enter_try(mtx) == 0 && panicstr == NULL)
		panic("mtx %p: taken while held (recursion, or its holder "
		    "went to sleep)", mtx);
}

int
mtx_enter_try(struct mutex *mtx)
{
	int s = IPL_NONE;

	if (mtx->mtx_owner != 0)
		return (0);
	if (mtx->mtx_wantipl != IPL_NONE)
		s = splraise(mtx->mtx_wantipl);
	mtx->mtx_owner = (unsigned long)curcpu();
	mtx->mtx_oldipl = s;
	return (1);
}

void
mtx_leave(struct mutex *mtx)
{
	int s;

	if (mtx->mtx_owner == 0 && panicstr == NULL)
		panic("mtx %p: released while not held", mtx);
	s = mtx->mtx_oldipl;
	mtx->mtx_owner = 0;
	if (mtx->mtx_wantipl != IPL_NONE)
		splx(s);
}
