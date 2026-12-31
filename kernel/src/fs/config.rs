//! /proc/config.gz: what programs that ask a Linux kernel for its options (LXC,
//! Docker's check, test suites) find here: the options whose work this kernel
//! does, and those among the often asked for whose work it does not.
use alloc::string::String;
use alloc::vec::Vec;

const HAS: &str = "64BIT ADVISE_SYSCALLS AIO ALLOW_DEV_COREDUMP ANON_INODES BINFMT_ELF BINFMT_SCRIPT BLOCK BLK_CGROUP BLK_DEV BLK_DEV_DM BLK_DEV_LOOP BLK_DEV_NVME BLK_DEV_SD \
BPF BPF_SYSCALL BRIDGE BTRFS_FS CFS_BANDWIDTH CGROUPS CGROUP_CPUACCT CGROUP_DEVICE CGROUP_FREEZER CGROUP_PIDS CGROUP_SCHED CHECKPOINT_RESTORE COREDUMP CPUSETS CRYPTO CROSS_MEMORY_ATTACH \
DEVMEM DEVPTS_FS DEVTMPFS DEVTMPFS_MOUNT DM_CRYPT DNOTIFY DRM ELF_CORE EPOLL EVENTFD EXT4_FS EXT4_FS_POSIX_ACL FAIR_GROUP_SCHED FANOTIFY FANOTIFY_ACCESS_PERMISSIONS FAT_FS FHANDLE FILE_LOCKING FUSE_FS FUTEX FUTEX_PI \
HIDRAW HIGH_RES_TIMERS INET INOTIFY_USER INPUT INPUT_EVDEV INPUT_UINPUT IO_URING IPC_NS IPV6 IP_MULTICAST ISO9660_FS KALLSYMS KCMP KEYS KSM MEMBARRIER MEMCG MEMFD_CREATE MISC_FILESYSTEMS MMU MSDOS_FS MULTIUSER \
NAMESPACES NET NETDEVICES NET_NS NF_CONNTRACK NF_NAT NO_HZ_COMMON NTFS3_FS NUMA OVERLAY_FS PACKET PCI PID_NS POSIX_MQUEUE POSIX_MQUEUE_SYSCTL POSIX_TIMERS PRINTK PROC_FS PROC_PAGE_MONITOR PROC_SYSCTL \
RELOCATABLE RANDOMIZE_BASE RT_MUTEXES SCSI SECCOMP SECCOMP_FILTER SECURITY SECURITY_LANDLOCK SECURITYFS SHMEM SIGNALFD SMP SND SOUND SWAP SYSCTL SYSFS SYSVIPC SYSVIPC_SYSCTL TIMERFD TIME_NS TMPFS TMPFS_POSIX_ACL TMPFS_XATTR TTY TUN \
UDF_FS UNIX UNIX98_PTYS USB USB_STORAGE USER_NS UTS_NS VETH VFAT_FS VIRTIO VIRTIO_BLK VIRTIO_NET VLAN_8021Q VT XFS_FS";
const LACKS: &str = "AUTOFS_FS BLK_DEV_INTEGRITY BSD_PROCESS_ACCT CRYPTO_USER_API FS_VERITY HUGETLBFS HWPOISON_INJECT KVM MANDATORY_FILE_LOCKING MODULES PREEMPT_RT PSI QFMT_V2 QUOTA RDS RSEQ STATIC_USERMODEHELPER TLS TRACING TRANSPARENT_HUGEPAGE UBSAN_SIGNED_OVERFLOW WATCH_QUEUE XFS_QUOTA ZRAM";

fn text() -> String {
    let mut s = String::from("#\n# FreeTNU: the options of Linux whose work this kernel does\n#\n");
    s.push_str(if cfg!(target_arch = "aarch64") { "CONFIG_ARM64=y\n" } else { "CONFIG_X86=y\nCONFIG_X86_64=y\nCONFIG_IA32_EMULATION=y\nCONFIG_X86_MSR=y\n" });
    for n in HAS.split_whitespace() { s.push_str("CONFIG_"); s.push_str(n); s.push_str("=y\n"); }
    for n in LACKS.split_whitespace() { s.push_str("# CONFIG_"); s.push_str(n); s.push_str(" is not set\n"); }
    s.push_str("CONFIG_HZ=1000\nCONFIG_NR_CPUS=256\nCONFIG_LSM=\"landlock\"\n");
    s
}

/// The file: gzip, stored as it is.
pub fn file() -> Vec<u8> {
    let t = text().into_bytes();
    let mut out: Vec<u8> = alloc::vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    let n = t.chunks(65535).count();
    for (i, c) in t.chunks(65535).enumerate() {
        let l = c.len() as u16;
        out.push((i + 1 == n) as u8);
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&(!l).to_le_bytes());
        out.extend_from_slice(c);
    }
    let crc = super::reader::crc32(&t);
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(t.len() as u32).to_le_bytes());
    out
}
