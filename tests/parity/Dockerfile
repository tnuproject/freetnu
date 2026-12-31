# The disk that both kernels run: Ubuntu, the Linux Test Project, programs to time.
FROM ubuntu:24.04 AS ltp
RUN apt-get update -q && apt-get install -yq --no-install-recommends build-essential autoconf automake pkg-config m4 bison flex curl ca-certificates xz-utils libaio-dev libcap-dev libacl1-dev libattr1-dev libnuma-dev libkeyutils-dev libmnl-dev libssl-dev libselinux1-dev uuid-dev liburing-dev >/dev/null
RUN curl -fsSL --retry 5 https://github.com/linux-test-project/ltp/releases/download/20260930/ltp-full-20260930.tar.xz | tar xJ -C /usr/src
RUN cd /usr/src/ltp-full-20260930 && ./configure --disable-metadata >/dev/null && make -j"$(nproc)" -k >/dev/null 2>&1; make -C /usr/src/ltp-full-20260930 -k install >/dev/null 2>&1; test -x /opt/ltp/testcases/bin/open01
RUN rm -rf /opt/ltp/share /opt/ltp/metadata; strip /opt/ltp/testcases/bin/* 2>/dev/null; true

FROM ubuntu:24.04
RUN apt-get update -q && DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends linux-image-virtual gcc make libc6-dev python3-minimal sqlite3 git xz-utils e2fsprogs dosfstools xfsprogs bc file procps iproute2 util-linux kmod sudo attr acl quota numactl libaio1t64 libnuma1 libkeyutils1 libmnl0 liburing2 openssl gdb-minimal >/dev/null && apt-get clean && rm -rf /var/lib/apt/lists/*
COPY --from=ltp /opt/ltp /opt/ltp
COPY run.sh bench.sh bench.c linux-init /parity/
RUN gcc -O2 -pthread -o /parity/bench /parity/bench.c && chmod +x /parity/* && useradd -m tester
RUN mkdir -p /m && ln -sf /proc/self/mounts /etc/mtab
