"""xts.py KEY IV PLAIN (hex): AES-XTS made of openssl's AES-ECB."""
import subprocess, sys
key, iv, p = (bytes.fromhex(x) for x in sys.argv[1:4])
def ecb(k, d): return subprocess.run(["openssl", "enc", f"-aes-{len(k) * 8}-ecb", "-K", k.hex(), "-nopad"], input=d, capture_output=True, check=True).stdout
h = len(key) // 2
t = int.from_bytes(ecb(key[h:], iv), "little"); tw = b""
for _ in range(len(p) // 16): tw += t.to_bytes(16, "little"); t = (t << 1) & (1 << 128) - 1 ^ (0x87 if t >> 127 else 0)
x = lambda a, b: bytes(i ^ j for i, j in zip(a, b))
print(x(ecb(key[:h], x(p, tw)), tw).hex())
