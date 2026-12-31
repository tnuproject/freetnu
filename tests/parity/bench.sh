#!/bin/bash
# In the guest: how fast. "@B name value unit"; the units with /s are better high, the others low.
export PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME=/root TERM=dumb; D=/parity/w; mkdir -p $D; cd $D
/parity/bench $D
ms() { local a b; a=$(date +%s%N); "$@" >/dev/null 2>&1; b=$(date +%s%N); echo $(((b - a) / 1000000)); }
best() { local n=$1 k=$2 m=999999999 i v; shift 2; for i in $(seq $k); do v=$(ms "$@"); [ $v -lt $m ] && m=$v; done; echo "@B $n $m ms"; }
cat > gen.py <<'P'
import os
for i in range(160):
    with open(f"f{i}.c","w") as f:
        f.write("#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <sys/socket.h>\n#include <pthread.h>\n")
        for k in range(40): f.write(f"int g{i}_{k}(int a){{int s=0;for(int i=0;i<a;i++)s+=i*{k}^(s>>3);if(s>9)printf(\"%d\\n\",s);return s;}}\n")
open("Makefile","w").write("all: $(patsubst %.c,%.o,$(wildcard f*.c))\n%.o: %.c\n\tgcc -O1 -c $< -o $@\n")
P
python3 gen.py; make -j4 >/dev/null 2>&1; clean() { rm -f f*.o; }
clean; best compile-160-files-j4 1 make -j$(nproc); clean; best compile-160-files-again 1 make -j$(nproc)
best shell-400-programs 3 bash -c 'for i in $(seq 400); do /bin/true; done'
best python-start-x20 3 bash -c 'for i in $(seq 20); do python3 -c "import json"; done'
best sqlite-20000-inserts 2 sqlite3 :memory: 'create table t(a,b);with recursive c(x) as (select 1 union all select x+1 from c where x<200000) insert into t select x,hex(randomblob(8)) from c;select count(*) from t a join t b using(a);'
rm -f d.db; best sqlite-300-commits 1 bash -c 'for i in $(seq 300); do echo "insert into t values($i);"; done | (echo "create table t(a);"; cat) | sqlite3 d.db'
best tar-usr-lib 2 bash -c 'tar cf - /usr/lib/x86_64-linux-gnu /usr/lib/python3* | wc -c'
best find-usr 3 bash -c 'find /usr -type f -printf %s,'
best xz-4-threads 1 bash -c 'head -c 60000000 /dev/zero | tr "\0" "a" | cat - /usr/bin/python3.12 | xz -T4 -1 -c'
cd /; rm -rf $D; echo "@END"
