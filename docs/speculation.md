# Speculative attacks

Processors work ahead: they guess where a program goes on and take it back when
they were wrong. What they did meanwhile leaves traces, and since Meltdown and
Spectre (2018) it is known how one program can read from them what belongs to
another, or to the kernel. Since 1.0 the kernel of FreeTNU works around these
faults on x86-64, each only where the processor has it.

```sh
grep . /sys/devices/system/cpu/vulnerabilities/*   # what yours has, and what is done
grep bugs /proc/cpuinfo | head -1
dmesg | grep CPU:
```

The words are those of Linux, so that tools that read them understand them.
"Vulnerable: … no microcode" means that the kernel does its part, and that the
firmware of the computer needs an update for the rest.

| Fault | What is done |
|---|---|
| Meltdown | programs run on page tables without the kernel (PTI); address spaces have numbers (PCID), so that little has to be forgotten at each call |
| Spectre 1 | addresses and numbers from programs are masked before they are used; fences behind `swapgs` |
| Spectre 2 | retpolines, or the processor's own protection (eIBRS, automatic IBRS); the stack of returns is filled at each switch; a barrier between programs that ask for it |
| Branch history (BHI) | `BHI_DIS_S`, or the history is overwritten on the way in |
| Retbleed, SRSO (AMD) | every return of the kernel goes through one that nobody else can have trained |
| Retbleed (Intel) | IBRS |
| ITS (Intel) | returns and indirect jumps lie in the safe half of a line |
| L1TF | page table entries of pages that are not there lead nowhere |
| MDS, TAA, MMIO, RFDS, TSA | the buffers of the processor are emptied on the way out |
| Store bypass | for programs that ask for it (`prctl`, `seccomp`) |
| SRBDS, GDS | what the microcode does is reported |

## Words for the command line

| Word | Effect |
|---|---|
| `mitigations=off` | none of it: faster, for computers that run only programs you trust |
| `pti=on`, `pti=off` | page tables of their own for programs, whatever the processor |
| `nopcid` | address spaces without numbers |
| `spectre_v2=auto`, `off`, `retpoline`, `ibrs` | how indirect branches are protected |
| `spectre_bhi=on`, `off` | the history of branches |
| `mds=full`, `off` | the buffers on the way out |
| `returns=plain`, `upper`, `inside`, `alias` | how the kernel returns (for trials) |

## What has been tried, and what not

Every combination above runs the kernel's own test programs on each change, in
virtual machines on servers with AMD's EPYC and in emulation. It has not been
tried on one of Intel's older processors, which need the most of them (on a
Xeon 6 it was, as it is delivered), nor has anybody attacked FreeTNU to see
whether the protections hold: they follow what Intel and AMD have written for
makers of systems. On **64-bit ARM** nothing is done yet, and
`vulnerabilities` says so.

What it costs is in the figures of each release (`tests/parity`): FreeTNU and
Linux are measured on the same machine, both with their protections and both
without.
