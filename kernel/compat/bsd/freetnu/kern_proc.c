/*
 * Tasks as the OpenBSD code sees them: curproc, and kernel threads
 * (kthread(9)) on FreeTNU's.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/filedesc.h>
#include <sys/kernel.h>
#include <sys/kthread.h>
#include <sys/malloc.h>
#include <sys/proc.h>
#include <sys/queue.h>

#include <uvm/uvm_extern.h>

#include <freetnu.h>

/* the boot and idle contexts, which are not tasks */
struct process process0;
struct proc proc0;

/*
 * Descriptors and address spaces are the Rust kernel's; code that takes
 * these from curproc only passes them on, to glue that does not look.
 */
static struct filedesc filedesc0 = {
	.fd_lock = RWLOCK_INITIALIZER("fdlock"),
	.fd_refcnt = 1
};
static struct vmspace vmspace0;

/* a task's proc and process, in one piece that Rust frees with the task */
struct freetnu_task {
	struct proc	p;
	struct process	pr;
};

static void
proc_setup(struct proc *p, struct process *pr, pid_t pid)
{
	p->p_p = pr;
	p->p_tid = pid;
	p->p_cpu = curcpu();
	p->p_stat = SONPROC;
	p->p_fd = &filedesc0;
	p->p_vmspace = &vmspace0;
	pr->ps_mainproc = p;
	pr->ps_pid = pid;
	TAILQ_INIT(&pr->ps_threads);
	TAILQ_INSERT_TAIL(&pr->ps_threads, p, p_thr_link);
}

/*
 * The slow half of curproc (sys/systm.h): the running task has no struct
 * proc yet, or there is no task.
 */
struct proc *
freetnu_curproc(void)
{
	struct freetnu_task *t;

	t = freetnu_curproc_alloc(sizeof(*t));
	if (t == NULL) {
		if (proc0.p_p == NULL) {
			proc_setup(&proc0, &process0, 0);
			strlcpy(process0.ps_comm, "swapper",
			    sizeof(process0.ps_comm));
		}
		return (&proc0);
	}
	if (t->p.p_p == NULL) {
		proc_setup(&t->p, &t->pr, freetnu_curpid());
		freetnu_curname(t->pr.ps_comm, sizeof(t->pr.ps_comm));
	}
	return (&t->p);
}

/* ---- kthread(9) ---- */

struct kthread_start {
	void		(*func)(void *);
	void		*arg;
	struct proc	*proc;	/* the new thread's, once it runs */
	int		wanted;	/* the creator waits for `proc' */
};

static void
kthread_trampoline(void *v)
{
	struct kthread_start *ks = v;
	void (*func)(void *) = ks->func;
	void *arg = ks->arg;

	if (ks->wanted) {
		ks->proc = curproc;
		wakeup(ks);
	} else
		free(ks, M_TEMP, sizeof(*ks));
	(*func)(arg);
	kthread_exit(0);
}

int
kthread_create(void (*func)(void *), void *arg, struct proc **newpp,
    const char *name)
{
	struct kthread_start *ks;

	ks = malloc(sizeof(*ks), M_TEMP, M_NOWAIT | M_ZERO);
	if (ks == NULL)
		return (ENOMEM);
	ks->func = func;
	ks->arg = arg;
	/*
	 * The caller gets the thread's proc if it can wait for the thread
	 * to start (which is always, outside of boot).
	 */
	ks->wanted = newpp != NULL && !cold && freetnu_can_sleep();
	freetnu_kthread_spawn(kthread_trampoline, ks, name);
	if (newpp != NULL)
		*newpp = NULL;
	if (ks->wanted) {
		while (ks->proc == NULL)
			tsleep_nsec(ks, PWAIT, "kthread", INFSLP);
		*newpp = ks->proc;
		free(ks, M_TEMP, sizeof(*ks));
	}
	return (0);
}

__dead void
kthread_exit(int ecode)
{
	if (ecode != 0)
		printf("WARNING: thread `%s' (%d) exits with status %d\n",
		    curproc->p_p->ps_comm, curproc->p_tid, ecode);
	freetnu_kthread_exit();
}

struct kthread_q {
	SIMPLEQ_ENTRY(kthread_q) kq_q;
	void		(*kq_func)(void *);
	void		*kq_arg;
};

static SIMPLEQ_HEAD(, kthread_q) kthread_q = SIMPLEQ_HEAD_INITIALIZER(kthread_q);
static int kthread_create_now;

/*
 * Defer the creation of a kernel thread until threads can run. The
 * function is called then, and creates the thread itself.
 */
void
kthread_create_deferred(void (*func)(void *), void *arg)
{
	struct kthread_q *kq;

	if (kthread_create_now) {
		(*func)(arg);
		return;
	}
	kq = malloc(sizeof(*kq), M_TEMP, M_NOWAIT | M_ZERO);
	if (kq == NULL)
		panic("unable to allocate kthread_q");
	kq->kq_func = func;
	kq->kq_arg = arg;
	SIMPLEQ_INSERT_TAIL(&kthread_q, kq, kq_q);
}

void
freetnu_kthread_run_deferred(void)
{
	struct kthread_q *kq;

	/* no longer need to defer kthread creation */
	kthread_create_now = 1;
	while ((kq = SIMPLEQ_FIRST(&kthread_q)) != NULL) {
		SIMPLEQ_REMOVE_HEAD(&kthread_q, kq_q);
		(*kq->kq_func)(kq->kq_arg);
		free(kq, M_TEMP, sizeof(*kq));
	}
}
