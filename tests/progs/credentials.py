import socket as S,struct,os,array
def ok(n,c): print(('ok   ' if c else 'FAIL ')+n)
def fails(f,*a):
    try: f(*a); return 0
    except OSError as e: return e.errno
me=(os.getpid(),os.getuid(),os.getgid())
for T in (S.SOCK_STREAM,S.SOCK_DGRAM,S.SOCK_SEQPACKET):
    a,b=S.socketpair(S.AF_UNIX,T); b.setsockopt(1,16,1); ok('opt',b.getsockopt(1,16)==1)
    a.send(b'one'); m=b.recvmsg(100,200); ok('cred %d'%T,m[0]==b'one' and [(x[0],x[1]) for x in m[1]]==[(1,2)] and struct.unpack('3i',m[1][0][2])==me)
    p=os.fork()
    if p==0: a.send(b'kid'); os._exit(0)
    os.waitpid(p,0); a.send(b'par'); m=b.recvmsg(100,200); ok('two',m[0]==b'kid' and struct.unpack('3i',m[1][0][2])[0]==p); m=b.recvmsg(100,200); ok('two2',m[0]==b'par' and struct.unpack('3i',m[1][0][2])==me)
    a.sendmsg([b'x'],[(1,2,struct.pack('3i',*me)),(1,1,array.array('i',[1]))]); m=b.recvmsg(100,200); ok('both',[(x[0],x[1]) for x in m[1]]==[(1,2),(1,1)])
    a.send(b'q'); m=b.recvmsg(100,0); ok('ctrunc',m[2]&8)
    ok('root-other',fails(a.sendmsg,[b'x'],[(1,2,struct.pack('3i',1,0,0))])==0); m=b.recvmsg(9,99); ok('as1',struct.unpack('3i',m[1][0][2])==(1,0,0))
    ok('nopid',fails(a.sendmsg,[b'x'],[(1,2,struct.pack('3i',99999,0,0))])==3)
    p=os.fork()
    if p==0:
        os.setgid(1000); os.setuid(1000); os._exit(0 if fails(a.sendmsg,[b'x'],[(1,2,struct.pack('3i',os.getpid(),0,0))])==1 and fails(a.sendmsg,[b'x'],[(1,2,struct.pack('3i',1,1000,1000))])==1 else 1)
    ok('eperm',os.waitpid(p,0)[1]==0)
    b.setsockopt(1,16,0); a.send(b'n'); ok('off',b.recvmsg(9,99)[1]==[])
u=S.socket(S.AF_INET,S.SOCK_DGRAM); u.bind(('0.0.0.0',0)); u.setsockopt(0,8,1); v=S.socket(S.AF_INET,S.SOCK_DGRAM); v.sendto(b'hey',('127.0.0.1',u.getsockname()[1])); m=u.recvmsg(9,99); ok('pktinfo',m[1][0][:2]==(0,8) and m[1][0][2][8:]==bytes([127,0,0,1]))
d=S.socket(S.AF_UNIX,S.SOCK_DGRAM); d.bind(''); n=d.getsockname(); ok('autobind',n[:1]==b'\0' and len(n)==6); e=S.socket(S.AF_UNIX,S.SOCK_DGRAM); e.bind('/tmp/es%d'%os.getpid()); e.sendto(b'z',n); ok('from',d.recvfrom(9)==(b'z','/tmp/es%d'%os.getpid()))
a,b=S.socketpair(S.AF_UNIX,S.SOCK_DGRAM); a.setblocking(0)
import select
while not fails(a.send,b'm'*4000): pass
ok('full',select.select([],[a],[],0)[1]==[]); b.recv(9999); ok('room',select.select([],[a],[],0)[1]==[a])
