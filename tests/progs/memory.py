import ctypes,os,mmap,tempfile
L=ctypes.CDLL(None,use_errno=True); V=ctypes.c_void_p; N=ctypes.c_size_t
L.mmap.restype=V; L.mmap.argtypes=[V,N,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_long]
L.mremap.restype=V; L.mremap.argtypes=[V,N,N,ctypes.c_int,V]
for f in (L.madvise,L.mprotect): f.argtypes=[V,N,ctypes.c_int]
L.munmap.argtypes=[V,N]; L.fallocate.argtypes=[ctypes.c_int,ctypes.c_int,ctypes.c_long,ctypes.c_long]; L.msync.argtypes=[V,N,ctypes.c_int]
P=4096; BAD=2**64-1
def ok(n,c): print(('ok   ' if c else 'FAIL ')+n, '' if c else ctypes.get_errno())
def new(n,prot=3,fl=0x22,fd=-1): return L.mmap(None,n*P,prot,fl,fd,0)
def rd(a): return ctypes.string_at(a,1)[0]
def wr(a,v): ctypes.memset(a,v,P)
def lines(): return [l for l in open('/proc/self/maps')]
def rss(): return int([l for l in open('/proc/self/status') if 'VmRSS' in l][0].split()[1])
a=new(8); [wr(a+i*P,i+1) for i in range(8)]
ok('dontneed',L.madvise(a+P,2*P,4)==0 and rd(a+P)==0 and rd(a+2*P)==0 and rd(a)==1 and rd(a+3*P)==4)
ok('free',L.madvise(a,P,8)==0 and rd(a) in (0,1))
wr(a+4*P,9); L.mprotect(a+4*P,P,0); ok('none',L.madvise(a+4*P,P,4)==0); L.mprotect(a+4*P,P,3); ok('none0',rd(a+4*P)==0)
ok('bad',L.madvise(a,P,99)==-1 and L.madvise(a,P,18)==-1 and L.madvise(a+1,P,4)==-1)
L.munmap(a+5*P,P); ok('gap',L.madvise(a+4*P,3*P,4)==-1 and rd(a+6*P)==0)
b=new(5000); r0=rss(); ctypes.memset(b,1,5000*P); r1=rss(); L.madvise(b,5000*P,4); r2=rss(); ok('rss %d %d %d'%(r0,r1,r2),r1-r0>15000 and r1-r2>15000)
pid=os.fork()
if pid==0: L.madvise(a+6*P,P,4); os._exit(0)
wr(a+7*P,7); os.waitpid(pid,0); ok('fork',rd(a+7*P)==7)
c=new(4); [wr(c+i*P,i+1) for i in range(4)]; L.mprotect(c+P,P,1); L.mprotect(c+P,P,3)
new(1); d=L.mremap(c,4*P,64*P,1,None); ok('mremap',d!=BAD and [rd(d+i*P) for i in range(5)]==[1,2,3,4,0])
L.mprotect(d,64*P,1); e=L.mremap(d,64*P,128*P,1,None); ok('mremap-ro',e!=BAD and [rd(e+i*P) for i in range(5)]==[1,2,3,4,0])
t=new(200); L.munmap(t,200*P); f=L.mremap(e,128*P,2*P,3,t); ok('mremap-fixed',f==t and rd(f+P)==2)
fd=os.memfd_create('x'); os.write(fd,b'z'*3*P); s=new(3,3,1,fd); ok('punch',L.fallocate(fd,3,P,P)==0 and rd(s+P)==0 and rd(s)==122 and rd(s+2*P)==122 and os.fstat(fd).st_size==3*P)
ok('remove',L.madvise(s+2*P,P,9)==0 and rd(s+2*P)==0 and os.pread(fd,1,2*P)==b'\0')
wr(s,5); ok('shared-dontneed',L.madvise(s,P,4)==0 and rd(s)==5)
open('/tmp/pf','wb').write(b'q'*2*P); g=os.open('/tmp/pf',os.O_RDWR); h=new(2,3,2,g); wr(h,1); ok('private-file',L.madvise(h,P,4)==0 and rd(h)==113)
m=new(2,3,1,g); wr(m,3); ok('msync',L.msync(m,2*P,4)==0 and os.pread(g,1,0)==b'\3' and L.msync(m,P,5)==-1)
n0=len(lines()); q=new(64); [L.mprotect(q+i*P,P,1) for i in range(0,64,2)]; n1=len(lines()); [L.mprotect(q+i*P,P,3) for i in range(0,64,2)]; ok('merge %d %d %d'%(n0,n1,len(lines())),len(lines())<=n0+1 and n1>n0+60)
import threading,time
ok('links1',os.stat('/proc/self/task').st_nlink==3 and os.stat('/proc/self/task/').st_nlink==3)
th=threading.Thread(target=time.sleep,args=(1,)); th.start(); ok('links2',os.stat('/proc/self/task').st_nlink==4); th.join(); time.sleep(.05); ok('links3',os.stat('/proc/self/task').st_nlink==3)
os.makedirs('/tmp/q/a/b'); os.mkdir('/tmp/q/c'); ok('links4',os.stat('/tmp/q').st_nlink==4 and os.stat('/tmp/q/c').st_nlink==2)
import fcntl
L.syscall.restype=ctypes.c_long
def sc(*a): return L.syscall(*[ctypes.c_long(x) if isinstance(x,int) else x for x in a])
ok('memfd-flags',sc(319,b'',-1)==-1 and sc(319,b'',8|16)==-1)
fd=os.memfd_create('s',3); os.ftruncate(fd,8192); os.write(fd,b'a'*100); A=lambda x: fcntl.fcntl(fd,1033,x)
def fails(f,*a):
    try: f(*a); return False
    except OSError as e: return e.errno
ok('seals0',fcntl.fcntl(fd,1034)==0)
w=new(2,3,1,fd); ok('seal-busy',fails(A,8)==16); L.munmap(w,2*P)
A(2); ok('shrink',fails(os.ftruncate,fd,4096)==1); os.ftruncate(fd,3*P); A(4); ok('grow',fails(os.ftruncate,fd,4*P)==1 and fails(os.pwrite,fd,b'x',3*P)==1 and os.pwrite(fd,b'xyz',3*P-1)==1)
A(8|1); ok('write',fails(os.write,fd,b'x')==1 and fails(A,1)==1 and fcntl.fcntl(fd,1034)==15 and new(1,3,1,fd)==BAD and rd(new(1,1,1,fd))==97 and new(1,3,2,fd)!=BAD)
ok('noseal',fcntl.fcntl(os.memfd_create('t'),1034)==1 and fails(fcntl.fcntl,g,1034)==22)
ok('mmap-fd-high',sc(9,0,P,1,2,fd|(0x32<<32),0)>0)
import tempfile,socket,select
r_,w_=os.pipe(); os.write(w_,b'hi'); ok('fd-pipe',os.stat('/proc/self/fd/%d'%r_).st_ino==os.fstat(r_).st_ino and os.read(os.open('/proc/self/fd/%d'%r_,0),2)==b'hi')
d_=os.open('/proc/self/fd',os.O_DIRECTORY); so=socket.socket(socket.AF_UNIX); t_=tempfile.TemporaryFile(); t_.write(b'gone'); t_.flush(); ep=select.epoll()
ok('fd-stat',all(not fails(lambda: os.stat(str(x),dir_fd=d_)) for x in [0,1,2,so.fileno()]) and all(os.path.samestat(os.stat('/proc/%d/fd/%d'%(os.getpid(),x)),os.fstat(x)) for x in (so.fileno(),t_.fileno(),r_,ep.fileno())))
ok('fd-sock',fails(os.open,'/proc/self/fd/%d'%so.fileno(),0)==6)
ok('fd-gone',os.read(os.open('/proc/self/fd/%d'%t_.fileno(),0),9)==b'gone' and os.readlink('/proc/self/fd/%d'%r_).startswith('pipe:['))
b_=ctypes.create_string_buffer(b'\xaa'*128,128); L.shmctl(0,3,b_); ok('shminfo',b_.raw[72:]==b'\xaa'*56)
import subprocess; ok('dev-stdin',subprocess.run(['cat','/dev/stdin'],input=b'abc',capture_output=True).stdout==b'abc' and subprocess.run('echo x > /dev/stdout; echo y > /dev/fd/1',shell=True,capture_output=True).stdout==b'x\ny\n')
