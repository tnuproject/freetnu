"""Pure-Python Ed25519 (RFC 8032) used to sign the universev2 index.
Slow but dependency-free; signing one index takes well under a second."""
import hashlib, os

p = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
d = -121665 * pow(121666, p - 2, p) % p
I = pow(2, (p - 1) // 4, p)

def _h(m): return hashlib.sha512(m).digest()
def _inv(x): return pow(x, p - 2, p)
def _xrecover(y):
    xx = (y * y - 1) * _inv(d * y * y + 1)
    x = pow(xx, (p + 3) // 8, p)
    if (x * x - xx) % p != 0: x = x * I % p
    if x % 2 != 0: x = p - x
    return x
By = 4 * _inv(5) % p
B = (_xrecover(By), By, 1, _xrecover(By) * By % p)

def _add(P, Q):
    A = (P[1] - P[0]) * (Q[1] - Q[0]) % p; Bv = (P[1] + P[0]) * (Q[1] + Q[0]) % p
    C = 2 * P[3] * Q[3] * d % p; D = 2 * P[2] * Q[2] % p
    E, F, G, H = Bv - A, D - C, D + C, Bv + A
    return (E * F % p, G * H % p, F * G % p, E * H % p)
def _mul(s, P):
    Q = (0, 1, 1, 0)
    while s > 0:
        if s & 1: Q = _add(Q, P)
        P = _add(P, P); s >>= 1
    return Q
def _enc(P):
    zi = _inv(P[2]); x = P[0] * zi % p; y = P[1] * zi % p
    return (y | ((x & 1) << 255)).to_bytes(32, "little")
def _dec(s):
    y = int.from_bytes(s, "little"); sign = y >> 255; y &= (1 << 255) - 1
    x = _xrecover(y)
    if x & 1 != sign: x = p - x
    return (x, y, 1, x * y % p)
def _secret_expand(k):
    h = _h(k); a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8; a |= 1 << 254
    return a, h[32:]

def keypair(seed=None):
    seed = seed or os.urandom(32)
    a, _ = _secret_expand(seed)
    return seed, _enc(_mul(a, B))

def public(seed): return keypair(seed)[1]

def sign(seed, msg):
    a, prefix = _secret_expand(seed)
    A = _enc(_mul(a, B))
    r = int.from_bytes(_h(prefix + msg), "little") % L
    R = _enc(_mul(r, B))
    h = int.from_bytes(_h(R + A + msg), "little") % L
    s = (r + h * a) % L
    return R + s.to_bytes(32, "little")

def verify(pub, msg, sig):
    if len(sig) != 64: return False
    A = _dec(pub); R = _dec(sig[:32]); s = int.from_bytes(sig[32:], "little")
    if s >= L: return False
    h = int.from_bytes(_h(sig[:32] + pub + msg), "little") % L
    P1 = _mul(s, B); P2 = _add(R, _mul(h, A))
    return _enc(P1) == _enc(P2)

if __name__ == "__main__":
    # RFC 8032 test vector 1
    sk = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    pk = public(sk)
    assert pk.hex() == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", pk.hex()
    sg = sign(sk, b"")
    assert sg.hex().startswith("e5564300c360ac72"), sg.hex()
    assert verify(pk, b"", sg) and not verify(pk, b"x", sg)
    print("ed25519 ok")
