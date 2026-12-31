//! The numbers of /proc/sys, one line each: what the kernel looks at itself has
//! a name that other files use; the last group is advice for parts that work in
//! another way here (it is kept and shown, as programs that set it expect).
use core::sync::atomic::{AtomicI64, Ordering};

pub struct Knob { pub path: &'static str, v: AtomicI64, pub min: i64, pub max: i64 }
impl Knob {
    const fn new(path: &'static str, v: i64, min: i64, max: i64) -> Knob { Knob { path, v: AtomicI64::new(v), min, max } }
    pub fn get(&self) -> i64 { self.v.load(Ordering::Relaxed) }
    pub fn set(&self, v: i64) { self.v.store(v, Ordering::Relaxed) }
    /// The value, and `then` in its place.
    pub fn take(&self, then: i64) -> i64 { self.v.swap(then, Ordering::Relaxed) }
}

macro_rules! knobs { ($($name:ident $path:literal $v:expr, $min:expr, $max:expr;)*) => {
    $(pub static $name: Knob = Knob::new($path, $v, $min, $max);)*
    pub static ALL: &[&Knob] = &[$(&$name),*];
} }
const INT: i64 = i32::MAX as i64;
const LONG: i64 = i64::MAX;

knobs! {
    // memory: 0 refuse only what could never be there, 1 never, 2 count it all
    OVERCOMMIT "vm/overcommit_memory" 0, 0, 2;
    OVERCOMMIT_RATIO "vm/overcommit_ratio" 50, 0, INT;
    OVERCOMMIT_KBYTES "vm/overcommit_kbytes" 0, 0, LONG;
    MAX_MAPS "vm/max_map_count" 1 << 20, 0, INT;
    MMAP_MIN "vm/mmap_min_addr" 4096, 0, LONG;
    PANIC_ON_OOM "vm/panic_on_oom" 0, 0, 2;
    // files
    NR_OPEN "fs/nr_open" crate::proc::MAX_FDS as i64, 64, 1 << 24;
    PIPE_MAX "fs/pipe-max-size" 1 << 20, 4096, 1 << 31;
    PIPE_SOFT "fs/pipe-user-pages-soft" 16384, 0, LONG;
    PIPE_HARD "fs/pipe-user-pages-hard" 0, 0, LONG;
    PROTECTED_LINKS "fs/protected_hardlinks" 1, 0, 1;
    PROTECTED_SYMLINKS "fs/protected_symlinks" 1, 0, 1;
    PROTECTED_FIFOS "fs/protected_fifos" 0, 0, 2;
    PROTECTED_REGULAR "fs/protected_regular" 0, 0, 2;
    SUID_DUMPABLE "fs/suid_dumpable" 0, 0, 2;
    LEASES "fs/leases-enable" 1, 0, 1;
    LEASE_BREAK "fs/lease-break-time" 45, 0, INT;
    DNOTIFY "fs/dir-notify-enable" 1, 0, 1;
    INOTIFY_INSTANCES "fs/inotify/max_user_instances" 1024, 0, INT;
    INOTIFY_WATCHES "fs/inotify/max_user_watches" 524_288, 0, INT;
    INOTIFY_EVENTS "fs/inotify/max_queued_events" 16384, 0, INT;
    FANOTIFY_GROUPS "fs/fanotify/max_user_groups" 128, 0, INT;
    FANOTIFY_MARKS "fs/fanotify/max_user_marks" 65536, 0, INT;
    FANOTIFY_EVENTS "fs/fanotify/max_queued_events" 16384, 0, INT;
    // System V
    SHMMAX "kernel/shmmax" i64::MAX - (1 << 24), 0, LONG;
    SHMALL "kernel/shmall" i64::MAX - (1 << 24), 0, LONG;
    SHMMNI "kernel/shmmni" 4096, 0, 32768;
    MSGMAX "kernel/msgmax" 8192, 0, INT;
    MSGMNB "kernel/msgmnb" 16384, 0, INT;
    MSGMNI "kernel/msgmni" 32000, 0, 32768;
    SHM_NEXT "kernel/shm_next_id" -1, 0, INT;
    MSG_NEXT "kernel/msg_next_id" -1, 0, INT;
    SEM_NEXT "kernel/sem_next_id" -1, 0, INT;
    MQ_QUEUES "fs/mqueue/queues_max" 256, 0, INT;
    MQ_MSGS "fs/mqueue/msg_max" 10, 1, 65536;
    MQ_SIZE "fs/mqueue/msgsize_max" 8192, 128, 16 << 20;
    MQ_MSGS_DEFAULT "fs/mqueue/msg_default" 10, 1, 65536;
    MQ_SIZE_DEFAULT "fs/mqueue/msgsize_default" 8192, 128, 16 << 20;
    // the kernel and its tasks
    TAINTED "kernel/tainted" 0, 0, LONG;
    RT_PERIOD "kernel/sched_rt_period_us" 1_000_000, 1, INT;
    RT_RUNTIME "kernel/sched_rt_runtime_us" 950_000, -1, INT;
    PID_MAX "kernel/pid_max" 4194304, 301, 4194304;
    RR_SLICE "kernel/sched_rr_timeslice_ms" 100, -INT, INT;
    DMESG_RESTRICT "kernel/dmesg_restrict" 0, 0, 1;
    USERNS "kernel/unprivileged_userns_clone" 1, 0, 1;
    MAX_USERNS "user/max_user_namespaces" 15000, 0, INT;
    MAX_MNTNS "user/max_mnt_namespaces" 15000, 0, INT;
    MAX_PIDNS "user/max_pid_namespaces" 15000, 0, INT;
    MAX_NETNS "user/max_net_namespaces" 15000, 0, INT;
    MAX_IPCNS "user/max_ipc_namespaces" 15000, 0, INT;
    MAX_UTSNS "user/max_uts_namespaces" 15000, 0, INT;
    MAX_CGNS "user/max_cgroup_namespaces" 15000, 0, INT;
    MAX_TIMENS "user/max_time_namespaces" 15000, 0, INT;
    FIRST_PORT "net/ipv4/ip_unprivileged_port_start" 1024, 0, 65535;
    // pages with the same content (mm/ksm.rs)
    KSM_RUN "/sys/kernel/mm/ksm/run" 0, 0, 2;
    KSM_PAGES "/sys/kernel/mm/ksm/pages_to_scan" 100, 0, 1 << 32;
    KSM_MS "/sys/kernel/mm/ksm/sleep_millisecs" 20, 0, 1 << 32;
    KSM_MAX "/sys/kernel/mm/ksm/max_page_sharing" 256, 2, INT;
    KSM_NODES "/sys/kernel/mm/ksm/merge_across_nodes" 1, 0, 1;
    KSM_SMART "/sys/kernel/mm/ksm/smart_scan" 1, 0, 1;
    KSM_ZERO "/sys/kernel/mm/ksm/use_zero_pages" 0, 0, 1;
    KSM_PRUNE "/sys/kernel/mm/ksm/stable_node_chains_prune_millisecs" 2000, 0, INT;
    // advice
    SWAPPINESS "vm/swappiness" 60, 0, 200;
    DIRTY_RATIO "vm/dirty_ratio" 20, 0, 100;
    DIRTY_BACK "vm/dirty_background_ratio" 10, 0, 100;
    DIRTY_BYTES "vm/dirty_bytes" 0, 0, LONG;
    DIRTY_EXPIRE "vm/dirty_expire_centisecs" 3000, 0, INT;
    DIRTY_WRITEBACK "vm/dirty_writeback_centisecs" 500, 0, INT;
    DIRTYTIME "vm/dirtytime_expire_seconds" 43200, 0, INT;
    CACHE_PRESSURE "vm/vfs_cache_pressure" 100, 0, INT;
    MIN_FREE "vm/min_free_kbytes" 16384, 0, INT;
    WATERMARK "vm/watermark_scale_factor" 10, 1, 3000;
    WATERMARK_BOOST "vm/watermark_boost_factor" 15000, 0, INT;
    PAGE_CLUSTER "vm/page-cluster" 3, 0, 31;
    OOM_KILL_SELF "vm/oom_kill_allocating_task" 0, 0, INT;
    OOM_DUMP "vm/oom_dump_tasks" 1, 0, INT;
    LAPTOP_MODE "vm/laptop_mode" 0, 0, INT;
    ZONE_RECLAIM "vm/zone_reclaim_mode" 0, 0, INT;
    STAT_INTERVAL "vm/stat_interval" 1, 0, INT;
    COMPACTION "vm/compaction_proactiveness" 20, 0, 100;
    LEGACY_LAYOUT "vm/legacy_va_layout" 0, 0, INT;
    USER_RESERVE "vm/user_reserve_kbytes" 131_072, 0, LONG;
    ADMIN_RESERVE "vm/admin_reserve_kbytes" 8192, 0, LONG;
    PERCPU_HIGH "vm/percpu_pagelist_high_fraction" 0, 0, INT;
    PANIC "kernel/panic" 0, -1, INT;
    PANIC_ON_OOPS "kernel/panic_on_oops" 0, 0, 1;
    PANIC_ON_WARN "kernel/panic_on_warn" 0, 0, 1;
    SYSRQ "kernel/sysrq" 1, 0, 511;
    CTRL_ALT_DEL "kernel/ctrl-alt-del" 0, 0, 1;
    CORE_USES_PID "kernel/core_uses_pid" 0, 0, 1;
    CORE_PIPE "kernel/core_pipe_limit" 0, 0, INT;
    THREADS_MAX "kernel/threads-max" 126_000, 1, INT;
    CHILD_FIRST "kernel/sched_child_runs_first" 0, 0, 1;
    SCHEDSTATS "kernel/sched_schedstats" 0, 0, 1;
    TIMER_MIGRATION "kernel/timer_migration" 1, 0, 1;
    NUMA_BALANCING "kernel/numa_balancing" 0, 0, 0;
    KPTR "kernel/kptr_restrict" 1, 0, 2;
    KEYS "kernel/keys/maxkeys" 200, 0, INT;
    KEY_BYTES "kernel/keys/maxbytes" 20_000, 0, INT;
    KEYS_ROOT "kernel/keys/root_maxkeys" 1_000_000, 0, INT;
    KEY_BYTES_ROOT "kernel/keys/root_maxbytes" 25_000_000, 0, INT;
    KEYS_GC "kernel/keys/gc_delay" 300, 0, INT;
    KEYS_STAY "kernel/keys/persistent_keyring_expiry" 259_200, 0, INT;
    PERF_PARANOID "kernel/perf_event_paranoid" 4, -1, 4;
    PERF_MLOCK "kernel/perf_event_mlock_kb" 516, 0, INT;
    PERF_RATE "kernel/perf_event_max_sample_rate" 100_000, 1, INT;
    HUNG_TASK "kernel/hung_task_timeout_secs" 0, 0, INT;
    WATCHDOG "kernel/watchdog_thresh" 10, 0, 60;
    MSGMNI_AUTO "kernel/auto_msgmni" 0, 0, 1;
    SHM_RMID "kernel/shm_rmid_forced" 0, 0, 1;
    PRINTK_RATE "kernel/printk_ratelimit" 5, 0, INT;
    PRINTK_BURST "kernel/printk_ratelimit_burst" 10, 0, INT;
    AIO_MAX "fs/aio-max-nr" 65536, 0, LONG;
    EPOLL_WATCHES "fs/epoll/max_user_watches" 3_000_000, 0, LONG;
    MOUNT_MAX "fs/mount-max" 100_000, 1, INT;
    RMEM_MAX "net/core/rmem_max" 212_992, 2304, INT;
    WMEM_MAX "net/core/wmem_max" 212_992, 4608, INT;
    RMEM_DEFAULT "net/core/rmem_default" 212_992, 2304, INT;
    WMEM_DEFAULT "net/core/wmem_default" 212_992, 4608, INT;
    OPTMEM "net/core/optmem_max" 131_072, 0, INT;
    BACKLOG "net/core/netdev_max_backlog" 1000, 0, INT;
    BUSY_READ "net/core/busy_read" 0, 0, INT;
    BUSY_POLL "net/core/busy_poll" 0, 0, INT;
    SYN_RETRIES "net/ipv4/tcp_syn_retries" 6, 1, 127;
    SYNACK_RETRIES "net/ipv4/tcp_synack_retries" 5, 0, 255;
    SYN_BACKLOG "net/ipv4/tcp_max_syn_backlog" 1024, 0, INT;
    SYNCOOKIES "net/ipv4/tcp_syncookies" 1, 0, 2;
    TIMESTAMPS "net/ipv4/tcp_timestamps" 1, 0, 2;
    SACK "net/ipv4/tcp_sack" 1, 0, 1;
    WINDOW_SCALING "net/ipv4/tcp_window_scaling" 1, 0, 1;
    FASTOPEN "net/ipv4/tcp_fastopen" 1, 0, 0xffff;
    TW_REUSE "net/ipv4/tcp_tw_reuse" 2, 0, 2;
    TW_BUCKETS "net/ipv4/tcp_max_tw_buckets" 65536, 0, INT;
    MTU_PROBING "net/ipv4/tcp_mtu_probing" 0, 0, 2;
    SLOW_START "net/ipv4/tcp_slow_start_after_idle" 1, 0, 1;
    RETRIES2 "net/ipv4/tcp_retries2" 15, 0, 255;
    NOTSENT "net/ipv4/tcp_notsent_lowat" 4_294_967_295, 0, 4_294_967_295;
    ECN "net/ipv4/tcp_ecn" 2, 0, 2;
    TTL "net/ipv4/ip_default_ttl" 64, 1, 255;
    NONLOCAL "net/ipv4/ip_nonlocal_bind" 0, 0, 1;
    ECHO_IGNORE "net/ipv4/icmp_echo_ignore_broadcasts" 1, 0, 1;
    IGMP_MAX "net/ipv4/igmp_max_memberships" 20, 0, INT;
    DGRAM_QLEN "net/unix/max_dgram_qlen" 512, 0, INT;
}

/// Texts that can be written: what is there from the start.
pub static TEXTS: [(&str, &str); 10] = [
    ("kernel/core_pattern", "core"), ("kernel/modprobe", "/sbin/modprobe"), ("kernel/acct", "4\t2\t30"), ("kernel/sem", "32000\t1024000000\t500\t32000"),
    ("net/ipv4/tcp_rmem", "4096\t131072\t6291456"), ("net/ipv4/tcp_wmem", "4096\t16384\t4194304"), ("net/ipv4/tcp_mem", "93213\t124287\t186426"), ("net/ipv4/udp_mem", "186429\t248574\t372858"),
    ("net/core/default_qdisc", "fq_codel"), ("net/ipv4/tcp_allowed_congestion_control", "reno cubic"),
];
