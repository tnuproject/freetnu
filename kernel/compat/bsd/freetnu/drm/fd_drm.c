/*
 * Files that stand for a driver's object and pass between programs: buffers
 * (dma-buf) and fences (sync_file). OpenBSD's `struct file' stays what the
 * drivers see; a program's descriptor holds one reference to it
 * (kernel/src/compat/gfx.rs).
 *
 * The ioctls and the polling of these files are Linux's; OpenBSD does not
 * have them. Compositors use both: they wait for a buffer or a fence to be
 * ready in their event loop, and turn a buffer's fences into a sync_file
 * and back.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/fcntl.h>
#include <sys/file.h>
#include <sys/filedesc.h>
#include <sys/malloc.h>
#include <sys/proc.h>
#include <sys/event.h>
#include <sys/selinfo.h>
#include <sys/stat.h>

#include <linux/dma-buf.h>
#include <linux/dma-resv.h>
#include <linux/dma-fence.h>
#include <linux/dma-fence-array.h>
#include <linux/dma-fence-chain.h>
#include <linux/sync_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_vma_manager.h>

#include <uvm/uvm_extern.h>
#include <uvm/uvm.h>

#include <freetnu.h>
#include "gfx.h"

struct gfile {
	struct file		f;	/* first: a file is one of these */
	struct dma_fence_cb	cb[2];	/* someone polls: tell them */
	struct dma_fence	*fence[2];
	char			name[32];
};

struct file *
fnew(struct proc *p)
{
	struct gfile *g;

	g = malloc(sizeof(*g), M_DRM, M_WAITOK | M_ZERO);
	mtx_init(&g->f.f_mtx, IPL_NONE);
	g->f.f_count = 1;
	g->f.f_flag = FREAD | FWRITE;
	return (&g->f);
}

/* ---- telling who polls ---- */

static void
fence_ready(struct dma_fence *fence, struct dma_fence_cb *cb)
{
	freetnu_gfx_poll_event();
}

static void
disarm(struct gfile *g, int i)
{
	if (g->fence[i] == NULL)
		return;
	dma_fence_remove_callback(g->fence[i], &g->cb[i]);
	dma_fence_put(g->fence[i]);
	g->fence[i] = NULL;
}

/* Is the fence done? If not, have an event when it is. */
static int
fence_poll(struct gfile *g, int i, struct dma_fence *fence)
{
	if (dma_fence_is_signaled(fence)) {
		if (g->fence[i] == fence)
			disarm(g, i);
		return (1);
	}
	if (g->fence[i] == fence)
		return (0);
	disarm(g, i);
	if (dma_fence_add_callback(fence, &g->cb[i], fence_ready) != 0)
		return (1);
	g->fence[i] = dma_fence_get(fence);
	return (0);
}

static int
resv_poll(struct gfile *g, int i, struct dma_resv *resv,
    enum dma_resv_usage usage)
{
	struct dma_resv_iter iter;
	struct dma_fence *fence;
	int ready = 1;

	dma_resv_iter_begin(&iter, resv, usage);
	dma_resv_for_each_fence_unlocked(&iter, fence) {
		if (dma_resv_iter_is_restarted(&iter))
			ready = 1;
		if (!fence_poll(g, i, fence)) {
			ready = 0;
			break;
		}
	}
	dma_resv_iter_end(&iter);
	return (ready);
}

int
fdrop(struct file *fp, struct proc *p)
{
	struct gfile *g = (struct gfile *)fp;
	int error = 0;

	KASSERT(fp->f_count == 0);
	disarm(g, 0);
	disarm(g, 1);
	if (fp->f_ops != NULL && fp->f_data != NULL)
		error = (*fp->f_ops->fo_close)(fp, p);
	free(g, M_DRM, sizeof(*g));
	return (error);
}

void
vfs_stall_barrier(void)
{
}

/* ---- descriptors ---- */

struct file *
fd_getfile(struct filedesc *fdp, int fd)
{
	struct file *fp = freetnu_gfx_fd_get(fd);

	if (fp != NULL)
		FREF(fp);
	return (fp);
}

int
fdalloc(struct proc *p, int want, int *result)
{
	int fd = freetnu_gfx_fd_reserve();

	if (fd < 0)
		return (EMFILE);
	*result = fd;
	return (0);
}

void
fdexpand(struct proc *p)
{
}

void
fdinsert(struct filedesc *fdp, int fd, int flags, struct file *fp)
{
	freetnu_gfx_fd_set(fd, fp, (flags & UF_EXCLOSE) != 0);
}

void
fdremove(struct filedesc *fdp, int fd)
{
	freetnu_gfx_fd_unset(fd);
}

/* ---- what the kernel asks of a file ---- */

void
freetnu_file_rele(void *v)
{
	struct file *fp = v;

	FRELE(fp, curproc);
}

const char *
freetnu_file_label(void *v)
{
	struct file *fp = v;

	return (fp->f_type == DTYPE_DMABUF ? "/dmabuf:" :
	    "anon_inode:sync_file");
}

int64_t
freetnu_file_size(void *v)
{
	struct file *fp = v;

	if (fp->f_type != DTYPE_DMABUF)
		return (-1);
	return (((struct dma_buf *)fp->f_data)->size);
}

#define LINUX_POLLIN	1
#define LINUX_POLLOUT	4

int
freetnu_file_poll(void *v)
{
	struct file *fp = v;
	struct gfile *g = v;
	struct dma_buf *buf;
	int r = 0;

	if (fp->f_type == DTYPE_SYNC)
		return (fence_poll(g, 0,
		    ((struct sync_file *)fp->f_data)->fence) ?
		    LINUX_POLLIN : 0);
	buf = fp->f_data;
	if (buf->resv == NULL)
		return (LINUX_POLLIN | LINUX_POLLOUT);
	/* readable: nobody writes; writable: nobody uses it at all */
	if (resv_poll(g, 0, buf->resv, DMA_RESV_USAGE_WRITE))
		r |= LINUX_POLLIN;
	if (resv_poll(g, 1, buf->resv, DMA_RESV_USAGE_READ))
		r |= LINUX_POLLOUT;
	return (r);
}

void *
freetnu_file_mmap(void *v, int prot, uint64_t *off, uint64_t len)
{
	struct file *fp = v;
	struct dma_buf *buf = fp->f_data;
	struct drm_gem_object *obj;

	if (fp->f_type != DTYPE_DMABUF || *off + len > round_page(buf->size))
		return (NULL);
	obj = buf->priv;	/* every exporter here is a GEM driver */
	if (obj->uao != NULL) {
		uao_reference(obj->uao);
		return (obj->uao);
	}
	if (obj->uobj.pgops == NULL)
		return (NULL);
	*off += drm_vma_node_start(&obj->vma_node) << PAGE_SHIFT;
	(*obj->uobj.pgops->pgo_reference)(&obj->uobj);
	return (&obj->uobj);
}

/* ---- Linux's ioctls (include/uapi/linux/dma-buf.h, sync_file.h) ---- */

struct sync_merge_data {
	char		name[32];
	int32_t		fd2;
	int32_t		fence;
	uint32_t	flags;
	uint32_t	pad;
};

struct sync_fence_info {
	char		obj_name[32];
	char		driver_name[32];
	int32_t		status;
	uint32_t	flags;
	uint64_t	timestamp_ns;
};

struct sync_file_info {
	char		name[32];
	int32_t		status;
	uint32_t	flags;
	uint32_t	num_fences;
	uint32_t	pad;
	uint64_t	sync_fence_info;
};

struct dma_buf_sync_file {
	uint32_t	flags;
	int32_t		fd;
};
#define DMA_BUF_SYNC_READ	1
#define DMA_BUF_SYNC_WRITE	2

#define NR(cmd)		((cmd) & 0xff)
#define GROUP(cmd)	(((cmd) >> 8) & 0xff)
#define SIZE(cmd)	(((cmd) >> 16) & 0x3fff)

/* The fences a fence is made of. */
static unsigned int
fence_parts(struct dma_fence *fence, struct dma_fence ***parts)
{
	struct dma_fence_array *array;

	if (fence->ops == &dma_fence_array_ops) {
		array = to_dma_fence_array(fence);
		*parts = array->fences;
		return (array->num_fences);
	}
	*parts = NULL;
	return (1);
}

/* One fence that is done when both are. A new reference, or NULL. */
static struct dma_fence *
fence_merge(struct dma_fence *a, struct dma_fence *b)
{
	struct dma_fence *in[2] = { a, b }, *f, **parts, **all;
	struct dma_fence_array *array;
	unsigned int i, j, k, n, count = 0, max = 0;

	for (i = 0; i < 2; i++)
		max += fence_parts(in[i], &parts);
	all = kmalloc_array(max, sizeof(*all), GFP_KERNEL);
	if (all == NULL)
		return (NULL);
	for (i = 0; i < 2; i++) {
		n = fence_parts(in[i], &parts);
		for (j = 0; j < n; j++) {
			f = parts != NULL ? parts[j] : in[i];
			if (dma_fence_is_signaled(f) && f->error == 0)
				continue;
			/* of one timeline, the later one is enough */
			for (k = 0; k < count; k++) {
				if (all[k]->context != f->context)
					continue;
				if (dma_fence_is_later(f, all[k])) {
					dma_fence_put(all[k]);
					all[k] = dma_fence_get(f);
				}
				break;
			}
			if (k == count)
				all[count++] = dma_fence_get(f);
		}
	}
	if (count <= 1) {
		f = count == 1 ? all[0] : dma_fence_get_stub();
		kfree(all);
		return (f);
	}
	array = dma_fence_array_create(count, all, dma_fence_context_alloc(1),
	    1, false);
	if (array == NULL) {
		while (count > 0)
			dma_fence_put(all[--count]);
		kfree(all);
		return (NULL);
	}
	return (&array->base);
}

/* A descriptor for a new sync_file; takes over the reference to `fence'. */
static int
fence_fd(struct dma_fence *fence, const char *name, int32_t *fdp)
{
	struct sync_file *sf;
	int fd;

	if (fence == NULL)
		return (ENOMEM);
	fd = get_unused_fd_flags(O_CLOEXEC);
	if (fd < 0) {
		dma_fence_put(fence);
		return (EMFILE);
	}
	sf = sync_file_create(fence);
	dma_fence_put(fence);
	if (sf == NULL) {
		put_unused_fd(fd);
		return (ENOMEM);
	}
	if (name != NULL)
		strlcpy(((struct gfile *)sf->file)->name, name, 32);
	fd_install(fd, sf->file);
	*fdp = fd;
	return (0);
}

static int
fence_state(struct dma_fence *f)
{
	if (!dma_fence_is_signaled(f))
		return (0);
	return (f->error < 0 ? f->error : 1);
}

static int
sync_info(struct gfile *g, struct sync_file_info *info)
{
	struct dma_fence *fence = ((struct sync_file *)g->f.f_data)->fence;
	struct dma_fence *f, **parts;
	struct sync_fence_info fi;
	unsigned int i, n = fence_parts(fence, &parts);
	int error;

	if (info->flags != 0 || info->pad != 0)
		return (EINVAL);
	if (info->num_fences != 0) {
		if (info->num_fences < n)
			return (EINVAL);
		for (i = 0; i < n; i++) {
			f = parts != NULL ? parts[i] : fence;
			memset(&fi, 0, sizeof(fi));
			if (f->ops->get_timeline_name)
				strlcpy(fi.obj_name,
				    f->ops->get_timeline_name(f),
				    sizeof(fi.obj_name));
			if (f->ops->get_driver_name)
				strlcpy(fi.driver_name,
				    f->ops->get_driver_name(f),
				    sizeof(fi.driver_name));
			fi.status = fence_state(f);
			if (fi.status != 0)
				fi.timestamp_ns = ktime_to_ns(f->timestamp);
			error = copyout(&fi, (void *)(info->sync_fence_info +
			    i * sizeof(fi)), sizeof(fi));
			if (error)
				return (error);
		}
	}
	strlcpy(info->name, g->name, sizeof(info->name));
	info->status = fence_state(fence);
	info->num_fences = n;
	return (0);
}

static int
sync_ioctl(struct gfile *g, u_long cmd, caddr_t data)
{
	struct sync_file *sf = g->f.f_data;
	struct sync_merge_data *m = (void *)data;
	struct dma_fence *other, *f;

	switch (NR(cmd)) {
	case 3:			/* SYNC_IOC_MERGE */
		if (SIZE(cmd) != sizeof(*m))
			return (EINVAL);
		if (m->flags != 0 || m->pad != 0)
			return (EINVAL);
		other = sync_file_get_fence(m->fd2);
		if (other == NULL)
			return (ENOENT);
		f = fence_merge(sf->fence, other);
		dma_fence_put(other);
		m->name[31] = '\0';
		return (fence_fd(f, m->name, &m->fence));
	case 4:			/* SYNC_IOC_FILE_INFO */
		if (SIZE(cmd) != sizeof(struct sync_file_info))
			return (EINVAL);
		return (sync_info(g, (void *)data));
	case 5:			/* SYNC_IOC_SET_DEADLINE: a hint */
		return (0);
	}
	return (ENOTTY);
}

static int
dmabuf_ioctl_linux(struct gfile *g, u_long cmd, caddr_t data)
{
	struct dma_buf *buf = g->f.f_data;
	struct dma_buf_sync_file *s = (void *)data;
	struct dma_fence *f = NULL;
	int error;

	switch (NR(cmd)) {
	case 0:			/* DMA_BUF_IOCTL_SYNC */
		/*
		 * The caches are coherent. What is left of the contract is
		 * to wait for the GPU before the processor looks.
		 */
		if (SIZE(cmd) != 8)
			return (EINVAL);
		if ((*(uint64_t *)data & 4) != 0 || buf->resv == NULL)
			return (0);	/* DMA_BUF_SYNC_END */
		error = dma_resv_wait_timeout(buf->resv,
		    dma_resv_usage_rw((*(uint64_t *)data & 2) != 0), true,
		    MAX_SCHEDULE_TIMEOUT);
		return (error < 0 ? -error : 0);
	case 1:			/* DMA_BUF_SET_NAME */
		return (0);
	case 2:			/* DMA_BUF_IOCTL_EXPORT_SYNC_FILE */
		if (SIZE(cmd) != sizeof(*s) || s->flags == 0 ||
		    (s->flags & ~(DMA_BUF_SYNC_READ | DMA_BUF_SYNC_WRITE)))
			return (EINVAL);
		if (buf->resv != NULL) {
			error = dma_resv_get_singleton(buf->resv,
			    dma_resv_usage_rw(
			    (s->flags & DMA_BUF_SYNC_WRITE) != 0), &f);
			if (error)
				return (-error);
		}
		if (f == NULL)
			f = dma_fence_get_stub();
		return (fence_fd(f, NULL, &s->fd));
	case 3:			/* DMA_BUF_IOCTL_IMPORT_SYNC_FILE */
		if (SIZE(cmd) != sizeof(*s) || s->flags == 0 ||
		    (s->flags & ~(DMA_BUF_SYNC_READ | DMA_BUF_SYNC_WRITE)))
			return (EINVAL);
		f = sync_file_get_fence(s->fd);
		if (f == NULL)
			return (EINVAL);
		error = 0;
		if (buf->resv != NULL) {
			struct dma_fence **parts;
			unsigned int i, n = fence_parts(f, &parts);

			dma_resv_lock(buf->resv, NULL);
			error = dma_resv_reserve_fences(buf->resv, n);
			for (i = 0; i < n && error == 0; i++)
				dma_resv_add_fence(buf->resv,
				    parts != NULL ? parts[i] : f,
				    (s->flags & DMA_BUF_SYNC_WRITE) ?
				    DMA_RESV_USAGE_WRITE :
				    DMA_RESV_USAGE_READ);
			dma_resv_unlock(buf->resv);
		}
		dma_fence_put(f);
		return (-error);
	}
	return (ENOTTY);
}

int
freetnu_file_ioctl(void *v, u_long cmd, caddr_t data)
{
	struct file *fp = v;

	if (fp->f_type == DTYPE_SYNC && GROUP(cmd) == '>')
		return (sync_ioctl(v, cmd, data));
	if (fp->f_type == DTYPE_DMABUF && GROUP(cmd) == 'b')
		return (dmabuf_ioctl_linux(v, cmd, data));
	return (ENOTTY);
}

/* ---- kqueue: there is none; whoever polls looks again ---- */

void
selwakeup(struct selinfo *sip)
{
	freetnu_gfx_poll_event();
}

void
klist_insert_locked(struct klist *list, struct knote *kn)
{
}

void
klist_remove_locked(struct klist *list, struct knote *kn)
{
}
