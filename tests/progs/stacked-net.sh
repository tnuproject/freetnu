#!/bin/sh
# Interfaces on top of others (kernel/src/net/virt.rs): VLAN, macvlan and VXLAN
# between two networks on one cable, one of them moved to a third network.
# Needs iproute2 (universev2) in the guest; every address must answer.
ip netns add A; ip netns add B; ip netns add C
ip link add a0 type veth peer name b0; ip link set a0 netns A; ip link set b0 netns B
A="ip netns exec A"; B="ip netns exec B"; C="ip netns exec C"
for x in A:a0:1 B:b0:2; do n=${x%%:*}; r=${x#*:}; d=${r%:*}; k=${r#*:}; N="ip netns exec $n"
 $N ip link set lo up; $N ip addr add 10.0.0.$k/24 dev $d; $N ip link set $d up
 $N ip link add link $d name $d.5 type vlan id 5; $N ip addr add 10.5.0.$k/24 dev $d.5; $N ip link set $d.5 up
 $N ip link add link $d name $d.6 type vlan id 6; $N ip addr add 10.6.0.$k/24 dev $d.6; $N ip link set $d.6 up
 $N ip link add link $d name m0 type macvlan mode bridge; $N ip addr add 10.7.0.$k/24 dev m0; $N ip link set m0 up
done
$A ip link add vx type vxlan id 42 remote 10.0.0.2 local 10.0.0.1 dstport 4789; $B ip link add vx type vxlan id 42 dstport 4789
$B bridge fdb append 00:00:00:00:00:00 dev vx dst 10.0.0.1 2>/dev/null || echo "no bridge program"
$A ip addr add 10.8.0.1/24 dev vx; $B ip addr add 10.8.0.2/24 dev vx; $A ip link set vx up; $B ip link set vx up
# one VLAN in a third network, its cable in the first
$A ip link add link a0 name c7 type vlan id 7; $A ip link set c7 netns C; $C ip addr add 10.9.0.1/24 dev c7; $C ip link set c7 up
$B ip link add link b0 name b0.7 type vlan id 7; $B ip addr add 10.9.0.2/24 dev b0.7; $B ip link set b0.7 up
$A ip -d link; $C ip -d link show c7
for t in "A 10.0.0.2" "A 10.5.0.2" "A 10.6.0.2" "A 10.7.0.2" "A 10.8.0.2" "B 10.8.0.1" "C 10.9.0.2"; do
 set -- $t; ip netns exec $1 ping -c 2 -W 2 $2 >/tmp/p 2>&1 && echo "ok   $t" || echo "FAIL $t"
done
