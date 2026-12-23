/*
 * OpenBSD's USB stack on FreeTNU's xHCI driver (kernel/src/drivers/xhci.rs).
 *
 * xhci.rs owns the controller: it finds devices, gives them addresses, and
 * runs the hubs, keyboards and disks itself. A device it has no driver for
 * is offered to OpenBSD's drivers here: this file is what usb(4), uhub(4)
 * and xhci(4) are in OpenBSD, all in one. Above it dev/usb/usbdi.c and
 * usb_subr.c are unchanged, and so are the drivers.
 *
 * There is one bus, usb0's uhub0, whatever the number of controllers. A
 * device is known to both sides by a number that is never used again
 * (`uid`), so nothing done late for a device that is gone can reach the one
 * that has taken its slot.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <sys/kernel.h>
#include <sys/kthread.h>
#include <sys/malloc.h>
#include <sys/queue.h>
#include <sys/rwlock.h>
#include <sys/timeout.h>

#include <machine/bus.h>
#include <machine/intr.h>

#include <dev/pci/pcivar.h>

#include <dev/usb/usb.h>
#include <dev/usb/usbdi.h>
#include <dev/usb/usbdivar.h>
#include <dev/usb/usb_mem.h>

#include <freetnu.h>

/* In Rust. */
#define FREETNU_USB_NEW		1
#define FREETNU_USB_GONE	2
int	freetnu_usb_event(uint32_t *uid, int *speed);
int	freetnu_usb_open(uint32_t uid, int ep, int type, int mps, int interval,
	    int burst);
void	freetnu_usb_close(uint32_t uid, int ep);
int	freetnu_usb_start(uint32_t uid, int ep, const void *request,
	    uint64_t pa, uint32_t len, int zlp, void *cookie);
int	freetnu_usb_stop(uint32_t uid, int ep);
int	freetnu_usb_done(void **cookie, int *code, uint32_t *actlen);
void	freetnu_usb_claim(uint32_t uid, int iface);
void	freetnu_usb_reset(uint32_t uid);

/* Called from Rust. */
void	freetnu_usb_intr(void);

/* xHCI completion codes, and one of our own: the device is gone */
#define CODE_SUCCESS	1
#define CODE_BABBLE	3
#define CODE_STALL	6
#define CODE_SHORT	13
#define CODE_GONE	255

struct freetnu_usb_dev {
	LIST_ENTRY(freetnu_usb_dev) ud_list;
	uint32_t	 ud_uid;
	struct usbd_port ud_port;	/* ud_port.device: the device */
};

struct freetnu_usb_pipe {
	struct usbd_pipe pipe;
	uint32_t	 uid;
};

struct freetnu_usb_softc {
	struct usbd_bus	 sc_bus;	/* starts with the struct device */
	LIST_HEAD(, freetnu_usb_dev) sc_devs;
	uint32_t	 sc_attaching;	/* uid of the device being set up */
};

static struct freetnu_usb_softc *freetnu_usb;

int	uhub_freetnu_match(struct device *, void *, void *);
void	uhub_freetnu_attach(struct device *, struct device *, void *);

const struct cfattach uhub_freetnu_ca = {
	sizeof(struct freetnu_usb_softc), uhub_freetnu_match,
	uhub_freetnu_attach
};

struct cfdriver uhub_cd = {
	NULL, "uhub", DV_DULL
};

/* ---- what usb.c has besides usb(4): the tasks of the drivers ---- */

struct rwlock	usbpalock = RWLOCK_INITIALIZER("usbpalock");
#ifdef USB_DEBUG
int		usbdebug;
#endif

static TAILQ_HEAD(, usb_task) usb_tasks = TAILQ_HEAD_INITIALIZER(usb_tasks);
static TAILQ_HEAD(, usb_task) usb_abort_tasks =
    TAILQ_HEAD_INITIALIZER(usb_abort_tasks);

void
usb_add_task(struct usbd_device *dev, struct usb_task *task)
{
	/*
	 * A thread that detaches `dev' may wait for its transfers to end:
	 * only the tasks that end them are still taken.
	 */
	if (usbd_is_dying(dev) && task->type != USB_TASK_TYPE_ABORT)
		return;
	if (!(task->state & USB_TASK_STATE_ONQ)) {
		if (task->type == USB_TASK_TYPE_ABORT)
			TAILQ_INSERT_TAIL(&usb_abort_tasks, task, next);
		else
			TAILQ_INSERT_TAIL(&usb_tasks, task, next);
		task->state |= USB_TASK_STATE_ONQ;
		task->dev = dev;
	}
	if (task->type == USB_TASK_TYPE_ABORT)
		wakeup(&usb_abort_tasks);
	else
		wakeup(&usb_tasks);
}

void
usb_rem_task(struct usbd_device *dev, struct usb_task *task)
{
	if (!(task->state & USB_TASK_STATE_ONQ))
		return;
	if (task->type == USB_TASK_TYPE_ABORT)
		TAILQ_REMOVE(&usb_abort_tasks, task, next);
	else
		TAILQ_REMOVE(&usb_tasks, task, next);
	task->state &= ~USB_TASK_STATE_ONQ;
	if (task->state == USB_TASK_STATE_NONE)
		wakeup(task);
}

void
usb_wait_task(struct usbd_device *dev, struct usb_task *task)
{
	while (task->state != USB_TASK_STATE_NONE)
		tsleep_nsec(task, PWAIT, "endtask", INFSLP);
}

void
usb_rem_wait_task(struct usbd_device *dev, struct usb_task *task)
{
	usb_rem_task(dev, task);
	usb_wait_task(dev, task);
}

static void
usb_task_run(struct usb_task *task, int dying)
{
	/* RUN before not ONQ: usb_wait_task() must see one of them */
	task->state |= USB_TASK_STATE_RUN;
	task->state &= ~USB_TASK_STATE_ONQ;
	if (!dying)
		task->fun(task->arg);
	task->state &= ~USB_TASK_STATE_RUN;
	if (task->state == USB_TASK_STATE_NONE)
		wakeup(task);
}

static void
usb_task_thread(void *arg)
{
	struct usb_task *task;

	for (;;) {
		if ((task = TAILQ_FIRST(&usb_tasks)) == NULL) {
			tsleep_nsec(&usb_tasks, PWAIT, "usbtsk", INFSLP);
			continue;
		}
		TAILQ_REMOVE(&usb_tasks, task, next);
		usb_task_run(task, usbd_is_dying(task->dev));
	}
}

static void
usb_abort_task_thread(void *arg)
{
	struct usb_task *task;

	for (;;) {
		if ((task = TAILQ_FIRST(&usb_abort_tasks)) == NULL) {
			tsleep_nsec(&usb_abort_tasks, PWAIT, "usbatsk",
			    INFSLP);
			continue;
		}
		TAILQ_REMOVE(&usb_abort_tasks, task, next);
		usb_task_run(task, 0);
	}
}

/* The device wants to be found again, as something else (new firmware). */
void
usb_needs_reattach(struct usbd_device *dev)
{
	freetnu_usb_reset(
	    ((struct freetnu_usb_pipe *)dev->default_pipe)->uid);
}

void
usb_needs_explore(struct usbd_device *dev, int first_explore)
{
}

/* usbd_reset_port() on the hub that is not there (dev/usb/usb_subr.c) */
usbd_status
freetnu_usb_reset_port(int uid)
{
	/* not while it is being set up: that would never end */
	if (freetnu_usb == NULL || freetnu_usb->sc_attaching == uid)
		return (USBD_IOERROR);
	freetnu_usb_reset(uid);
	return (USBD_NORMAL_COMPLETION);
}

void
usb_schedsoftintr(struct usbd_bus *bus)
{
	softintr_schedule(bus->soft);
}

void
usb_tap(struct usbd_bus *bus, struct usbd_xfer *xfer, uint8_t dir)
{
}

/* ---- transfers: what xhci(4) does ---- */

static int
pipe_ep(struct usbd_pipe *pipe)
{
	return (pipe->endpoint->edesc->bEndpointAddress);
}

static uint32_t
pipe_uid(struct usbd_pipe *pipe)
{
	return (((struct freetnu_usb_pipe *)pipe)->uid);
}

static void
freetnu_usb_finish(struct usbd_xfer *xfer, usbd_status status)
{
	xfer->status = status;
	timeout_del(&xfer->timeout_handle);
	usb_rem_task(xfer->device, &xfer->abort_task);
	usb_transfer_complete(xfer);
}

/* The transfers that have ended, at IPL_SOFTUSB. */
static void
freetnu_usb_softintr(void *arg)
{
	struct freetnu_usb_softc *sc = arg;
	struct usbd_xfer *xfer;
	void *cookie;
	uint32_t actlen;
	usbd_status status;
	int code, s;

	s = splraise(IPL_SOFTUSB);
	/* a driver must not make synchronous requests from here */
	sc->sc_bus.intr_context++;
	while (freetnu_usb_done(&cookie, &code, &actlen)) {
		xfer = cookie;
		switch (code) {
		case CODE_SUCCESS:
		case CODE_SHORT:
			status = USBD_NORMAL_COMPLETION;
			break;
		case CODE_STALL:
		case CODE_BABBLE:
			status = USBD_STALLED;
			break;
		default:
			status = USBD_IOERROR;
			break;
		}
		xfer->actlen = actlen;
		if (actlen != 0)
			usb_syncmem(&xfer->dmabuf, 0, actlen,
			    usbd_xfer_isread(xfer) ?
			    BUS_DMASYNC_POSTREAD : BUS_DMASYNC_POSTWRITE);
		freetnu_usb_finish(xfer, status);
	}
	sc->sc_bus.intr_context--;
	splx(s);
	/* and devices that have come or gone */
	wakeup(&sc->sc_devs);
}

/* Something has happened: from the controller's interrupt or the clock. */
void
freetnu_usb_intr(void)
{
	int s;

	if (freetnu_usb == NULL || cold)
		return;
	s = freetnu_intr_enter(IPL_USB);
	softintr_schedule(freetnu_usb->sc_bus.soft);
	freetnu_intr_leave(s);
}

static void
freetnu_usb_abort_status(struct usbd_xfer *xfer, usbd_status status)
{
	struct usbd_pipe *pipe = xfer->pipe;

	if (xfer->status == USBD_NOT_STARTED) {
		freetnu_usb_finish(xfer, status);
		return;
	}
	if (xfer->status != USBD_IN_PROGRESS)
		return;
	timeout_del(&xfer->timeout_handle);
	usb_rem_task(xfer->device, &xfer->abort_task);
	if (freetnu_usb_stop(pipe_uid(pipe), pipe_ep(pipe)))
		freetnu_usb_finish(xfer, status);
	else	/* it had just ended by itself */
		freetnu_usb_softintr(freetnu_usb);
}

static void
freetnu_usb_abort(struct usbd_xfer *xfer)
{
	freetnu_usb_abort_status(xfer, USBD_CANCELLED);
}

static void
freetnu_usb_timeout_task(void *arg)
{
	int s = splusb();

	freetnu_usb_abort_status(arg, USBD_TIMEOUT);
	splx(s);
}

static void
freetnu_usb_timeout(void *arg)
{
	struct usbd_xfer *xfer = arg;

	usb_init_task(&xfer->abort_task, freetnu_usb_timeout_task, xfer,
	    USB_TASK_TYPE_ABORT);
	usb_add_task(xfer->device, &xfer->abort_task);
}

static usbd_status
freetnu_usb_xfer_start(struct usbd_xfer *xfer)
{
	struct usbd_pipe *pipe = xfer->pipe;
	int control = xfer->rqflags & URQ_REQUEST;
	uint32_t len = control ? UGETW(xfer->request.wLength) : xfer->length;
	int mps = UE_GET_SIZE(UGETW(pipe->endpoint->edesc->wMaxPacketSize));
	int zlp, s;

	zlp = !control && (xfer->flags & USBD_FORCE_SHORT_XFER) && len != 0 &&
	    mps != 0 && len % mps == 0;
	if (len != 0)
		usb_syncmem(&xfer->dmabuf, 0, len, usbd_xfer_isread(xfer) ?
		    BUS_DMASYNC_PREREAD : BUS_DMASYNC_PREWRITE);

	s = splusb();
	if (freetnu_usb_start(pipe_uid(pipe), pipe_ep(pipe),
	    control ? &xfer->request : NULL,
	    len != 0 ? DMAADDR(&xfer->dmabuf, 0) : 0, len, zlp, xfer) != 0) {
		splx(s);
		return (USBD_IOERROR);
	}
	xfer->status = USBD_IN_PROGRESS;
	if (xfer->timeout != 0) {
		timeout_del(&xfer->timeout_handle);
		timeout_set(&xfer->timeout_handle, freetnu_usb_timeout, xfer);
		timeout_add_msec(&xfer->timeout_handle, xfer->timeout);
	}
	splx(s);
	return (USBD_IN_PROGRESS);
}

/*
 * The first of a pipe's queue goes to the controller, the rest follow from
 * usb_transfer_complete(). One that cannot be started has to leave the queue
 * again, where the caller believes it is not.
 */
static usbd_status
freetnu_usb_transfer(struct usbd_xfer *xfer)
{
	struct usbd_pipe *pipe = xfer->pipe;
	usbd_status err;

	err = usb_insert_transfer(xfer);
	if (err)
		return (err);
	err = freetnu_usb_xfer_start(SIMPLEQ_FIRST(&pipe->queue));
	if (err != USBD_IN_PROGRESS && SIMPLEQ_FIRST(&pipe->queue) == xfer) {
		SIMPLEQ_REMOVE_HEAD(&pipe->queue, next);
#ifdef DIAGNOSTIC
		xfer->busy_free = XFER_FREE;
#endif
		pipe->running = 0;
	}
	return (err);
}

static usbd_status
freetnu_usb_intr_transfer(struct usbd_xfer *xfer)
{
	/* usbd_open_pipe_intr(): the same transfer over and over */
	if (xfer->pipe->intrxfer == xfer)
		xfer->pipe->repeat = 1;
	return (freetnu_usb_transfer(xfer));
}

static void
freetnu_usb_intr_done(struct usbd_xfer *xfer)
{
	if (xfer->pipe->repeat && xfer->status != USBD_CANCELLED &&
	    xfer->status != USBD_TIMEOUT)
		(void)freetnu_usb_xfer_start(xfer);
}

static void
freetnu_usb_noop(struct usbd_xfer *xfer)
{
}

static void
freetnu_usb_pipe_close(struct usbd_pipe *pipe)
{
	freetnu_usb_close(pipe_uid(pipe), pipe_ep(pipe));
}

static void
freetnu_usb_cleartoggle(struct usbd_pipe *pipe)
{
	/* the reset of a halted endpoint clears it (xhci.rs) */
}

static const struct usbd_pipe_methods freetnu_usb_methods = {
	.transfer = freetnu_usb_transfer,
	.start = freetnu_usb_xfer_start,
	.abort = freetnu_usb_abort,
	.close = freetnu_usb_pipe_close,
	.cleartoggle = freetnu_usb_cleartoggle,
	.done = freetnu_usb_noop,
};

static const struct usbd_pipe_methods freetnu_usb_intr_methods = {
	.transfer = freetnu_usb_intr_transfer,
	.start = freetnu_usb_xfer_start,
	.abort = freetnu_usb_abort,
	.close = freetnu_usb_pipe_close,
	.cleartoggle = freetnu_usb_cleartoggle,
	.done = freetnu_usb_intr_done,
};

static usbd_status
freetnu_usb_open_pipe(struct usbd_pipe *pipe)
{
	struct freetnu_usb_softc *sc = (void *)pipe->device->bus;
	struct freetnu_usb_pipe *fp = (void *)pipe;
	usb_endpoint_descriptor_t *ed = pipe->endpoint->edesc;
	usb_endpoint_ss_comp_descriptor_t *ss = pipe->endpoint->esscd;
	int type = UE_GET_XFERTYPE(ed->bmAttributes);
	int mps = UGETW(ed->wMaxPacketSize);
	int ival = pipe->interval, burst = 0;

	if (pipe->device->default_pipe == NULL) {
		/* the control pipe of the device usbd_new_device() sets up */
		fp->uid = sc->sc_attaching;
		pipe->methods = &freetnu_usb_methods;
		return (USBD_NORMAL_COMPLETION);
	}
	fp->uid = pipe_uid(pipe->device->default_pipe);
	pipe->methods = type == UE_INTERRUPT ? &freetnu_usb_intr_methods :
	    &freetnu_usb_methods;
	if (type == UE_ISOCHRONOUS)
		return (USBD_INVAL);

	if (ival == USBD_DEFAULT_INTERVAL)
		ival = ed->bInterval;
	if (pipe->device->speed == USB_SPEED_HIGH && type == UE_INTERRUPT)
		burst = UE_GET_TRANS(mps);
	else if (pipe->device->speed == USB_SPEED_SUPER && ss != NULL &&
	    ss->bMaxBurst < 16)
		burst = ss->bMaxBurst;

	if (freetnu_usb_open(fp->uid, ed->bEndpointAddress, type,
	    UE_GET_SIZE(mps), ival, burst) != 0)
		return (USBD_IOERROR);
	return (USBD_NORMAL_COMPLETION);
}

static struct usbd_xfer *
freetnu_usb_allocx(struct usbd_bus *bus)
{
	struct usbd_xfer *xfer;

	xfer = malloc(sizeof(*xfer), M_USB, M_NOWAIT | M_ZERO);
#ifdef DIAGNOSTIC
	if (xfer != NULL)
		xfer->busy_free = XFER_FREE;
#endif
	return (xfer);
}

static void
freetnu_usb_freex(struct usbd_bus *bus, struct usbd_xfer *xfer)
{
	free(xfer, M_USB, sizeof(*xfer));
}

static const struct usbd_bus_methods freetnu_usb_bus_methods = {
	.open_pipe = freetnu_usb_open_pipe,
	.soft_intr = freetnu_usb_softintr,
	.allocx = freetnu_usb_allocx,
	.freex = freetnu_usb_freex,
};

/* ---- devices come and go: what uhub(4) does ---- */

static void
freetnu_usb_new(struct freetnu_usb_softc *sc, uint32_t uid, int speed)
{
	struct freetnu_usb_dev *ud;
	struct usbd_device *dev;
	int i;

	ud = malloc(sizeof(*ud), M_USB, M_WAITOK | M_ZERO);
	ud->ud_uid = uid;
	ud->ud_port.power = 900;	/* mA: the most a port may give */
	sc->sc_attaching = uid;
	/* the port's number is what uaa.port and usbd_reset_port() get */
	if (usbd_new_device(&sc->sc_bus.bdev, &sc->sc_bus, 1, speed, uid,
	    &ud->ud_port) != USBD_NORMAL_COMPLETION ||
	    (dev = ud->ud_port.device) == NULL) {
		sc->sc_attaching = 0;
		free(ud, M_USB, sizeof(*ud));
		return;
	}
	sc->sc_attaching = 0;
	LIST_INSERT_HEAD(&sc->sc_devs, ud, ud_list);

	/* programs (usbfs) may have the interfaces no driver has taken */
	if (dev->ndevs == 0)
		return;
	if (dev->ifaces == NULL) {
		freetnu_usb_claim(uid, -1);
		return;
	}
	for (i = 0; i < dev->cdesc->bNumInterfaces; i++)
		if (usbd_iface_claimed(dev, i))
			freetnu_usb_claim(uid,
			    dev->ifaces[i].idesc->bInterfaceNumber);
	if (!usbd_iface_claimed(dev, 0) && dev->ndevs == 1 &&
	    dev->cdesc->bNumInterfaces == 1)
		freetnu_usb_claim(uid, -1);
}

static void
freetnu_usb_gone(struct freetnu_usb_softc *sc, uint32_t uid)
{
	struct freetnu_usb_dev *ud;

	LIST_FOREACH(ud, &sc->sc_devs, ud_list)
		if (ud->ud_uid == uid)
			break;
	if (ud == NULL)
		return;
	LIST_REMOVE(ud, ud_list);
	if (usbd_detach(ud->ud_port.device, &sc->sc_bus.bdev) == 0)
		free(ud, M_USB, sizeof(*ud));
	else	/* its driver holds on to it: so does the memory */
		printf("%s: device %u did not detach\n",
		    sc->sc_bus.bdev.dv_xname, uid);
}

static void
freetnu_usb_explore_thread(void *arg)
{
	struct freetnu_usb_softc *sc = arg;
	uint32_t uid;
	int speed;

	for (;;) {
		switch (freetnu_usb_event(&uid, &speed)) {
		case FREETNU_USB_NEW:
			freetnu_usb_new(sc, uid, speed);
			break;
		case FREETNU_USB_GONE:
			freetnu_usb_gone(sc, uid);
			break;
		default:
			/* the time limit is for a wake-up between the two */
			tsleep_nsec(&sc->sc_devs, PWAIT, "usbdev",
			    SEC_TO_NSEC(1));
			break;
		}
	}
}

static void
freetnu_usb_threads(void *arg)
{
	if (kthread_create(usb_abort_task_thread, NULL, NULL, "usbatsk") ||
	    kthread_create(usb_task_thread, NULL, NULL, "usbtask") ||
	    kthread_create(freetnu_usb_explore_thread, arg, NULL, "usbdev"))
		printf("uhub0: cannot create the USB threads\n");
}

int
uhub_freetnu_match(struct device *parent, void *match, void *aux)
{
	struct pcibus_attach_args *pba = aux;

	return (strcmp(pba->pba_busname, "usb") == 0);
}

void
uhub_freetnu_attach(struct device *parent, struct device *self, void *aux)
{
	struct freetnu_usb_softc *sc = (struct freetnu_usb_softc *)self;
	struct pcibus_attach_args *pba = aux;

	printf(": USB devices for OpenBSD's drivers\n");
	LIST_INIT(&sc->sc_devs);
	sc->sc_bus.methods = &freetnu_usb_bus_methods;
	sc->sc_bus.pipe_size = sizeof(struct freetnu_usb_pipe);
	sc->sc_bus.usbrev = USBREV_3_0;
	sc->sc_bus.dmatag = pba->pba_dmat;
	sc->sc_bus.dmaflags = BUS_DMA_64BIT;
	sc->sc_bus.soft = softintr_establish(IPL_SOFTUSB,
	    freetnu_usb_softintr, sc);
	freetnu_usb = sc;
	kthread_create_deferred(freetnu_usb_threads, sc);
}
