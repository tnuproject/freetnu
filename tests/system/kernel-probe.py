import ctypes,os,select,signal,socket,resource
l=ctypes.CDLL(None,use_errno=True)
def e(n,*a):
    ctypes.set_errno(0); r=l.syscall(n,*[ctypes.c_long(x) for x in (a or (-1,)*6)]); return 0 if r>=0 else ctypes.get_errno()
N={'ptrace':101,'clone3':435,'pidfd_open':434,'pidfd_send_signal':424,'pidfd_getfd':438,'kcmp':312,'process_vm_readv':310,'personality':135,'rseq':334,'seccomp':317,'sched_setattr':314,'ioprio_set':251,'rt_sigqueueinfo':129,'timer_create':222,'mbind':237,'mlock2':325,'pkey_alloc':330,'userfaultfd':323,'remap_file_pages':216,'statx':332,'openat2':437,'copy_file_range':326,'splice':275,'tee':276,'vmsplice':278,'name_to_handle_at':303,'fsopen':430,'move_mount':429,'io_setup':206,'io_uring_setup':425,'quotactl':179,'swapon':167,'msgget':68,'mq_open':240,'add_key':248,'adjtimex':159,'clock_adjtime':305,'init_module':175,'finit_module':313,'setns':308,'fanotify_init':300,'bpf':321,'perf_event_open':298,'membarrier':324,'landlock':444,'preadv2':327,'execveat':322,'syncfs':306,'futex_waitv':449,'getcpu':309,'epoll_pwait2':441,'faccessat2':439,'kexec':246,'process_madvise':440}
print('ENOSYS:',*[k for k,v in N.items() if e(v)==38])
for n,f in [('uts',0x4000000),('ipc',0x8000000),('user',0x10000000),('pid',0x20000000),('net',0x40000000),('cgroup',0x2000000),('time',0x80),('mnt',0x20000)]:
    p=os.fork()
    if not p: os._exit(e(272,f))
    print('ns',n,os.waitstatus_to_exitcode(os.waitpid(p,0)[1]),end=' ')
print()
a,b=socket.socketpair(); ep=select.epoll(); ep.register(a,select.EPOLLIN|select.EPOLLET); b.send(b'x'); print('ET',len(ep.poll(0)),len(ep.poll(0)))
c=[0]; signal.signal(signal.SIGRTMIN+1,lambda *x:c.__setitem__(0,c[0]+1))
os.mkfifo('/tmp/ff'); print('fifo ok'); open('/tmp/x1','w').write('1');open('/tmp/x2','w').write('2'); print('xchg',e(316,-100,id(b'/tmp/x1\0')+32,-100,id(b'/tmp/x2\0')+32,2))
print(open('/tmp/x1').read(),open('/tmp/x2').read())
B=ctypes.create_string_buffer(256); print('statx',e(332,-100,id(b'/usr/bin/tar\0')+32,0,0xfff,ctypes.addressof(B))); import struct; q=os.stat('/usr/bin/tar'); v=struct.unpack('<IIQIIIHHQQQQqIiqIiqIiqIiIIII',B.raw[:144]); print(v[0]==0x7ff, (v[3],v[4],v[5],v[6],v[8],v[9],v[10])==(q.st_nlink,q.st_uid,q.st_gid,q.st_mode,q.st_ino,q.st_size,q.st_blocks), v[21]==int(q.st_mtime), (v[26],v[27])==(os.major(q.st_dev),os.minor(q.st_dev)))
try: os.mknod('/tmp/nn',0o20666,os.makedev(1,3)); print('mknod ok')
except OSError as x: print(x)
print(os.sched_getaffinity(0), os.getpriority(0,0), os.nice(3))
os.setpriority(0,0,5); print('prio',os.getpriority(0,0))
r=os.fork()
if not r:
    resource.setrlimit(resource.RLIMIT_FSIZE,(10,10)); signal.signal(signal.SIGXFSZ,signal.SIG_IGN)
    try: os.write(os.open('/tmp/big',65),b'x'*100); print('fsize not enforced') if os.stat('/tmp/big').st_size>10 else print('fsize enforced')
    except OSError as x: print('fsize',x)
    resource.setrlimit(resource.RLIMIT_AS,(1<<27,1<<27))
    try: bytearray(1<<28); print('AS not enforced')
    except MemoryError: print('AS enforced')
    os._exit(0)
os.wait()
print('maxrss',resource.getrusage(0).ru_maxrss,resource.getrusage(0).ru_minflt)
for f in ('AF_ALG 38','AF_VSOCK 40','AF_BLUETOOTH 31','AF_NETLINKuevent 16'):
    n,k=f.split(); 
    try: s=socket.socket(int(k),3 if k=='16' else 5 if k in('38',) else 1,15 if k=='16' else 0); print(n,'ok')
    except OSError as x: print(n,x.strerror)
print(sorted(os.listdir('/proc/self'))); print(sorted(x for x in os.listdir('/proc') if not x.isdigit())); print(sorted(os.listdir('/dev')))
print(open('/proc/filesystems').read().split())
