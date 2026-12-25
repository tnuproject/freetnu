# virtual cables, a bridge, forwarding, masquerading, a published port, tun
P() { echo "$1: $([ "$2" = 0 ] && echo ok || echo FAILED)"; }
ip netns add a; P "netns add" $?
ip netns add b
ip link add br0 type bridge; P bridge $?
ip addr add 10.9.0.1/24 dev br0; ip link set br0 up
for n in a b; do
  ip link add v$n type veth peer name p$n; P "veth $n" $?
  ip link set p$n netns $n; P "move $n" $?
  ip link set v$n master br0; ip link set v$n up
  ip netns exec $n ip link set p$n name eth0
  ip netns exec $n ip link set lo up; ip netns exec $n ip link set eth0 up
done
ip netns exec a ip addr add 10.9.0.2/24 dev eth0; ip netns exec b ip addr add 10.9.0.3/24 dev eth0
for n in a b; do ip netns exec $n ip route add default via 10.9.0.1; done
sleep 1; ip -br link; ip netns exec a ip -br addr
ip netns exec a ping -c 3 -W 2 10.9.0.1 | tail -2; ip netns exec a ping -c 2 -W 2 10.9.0.1 >/dev/null; P "a to host" $?
ip netns exec a ping -c 3 -W 2 10.9.0.3 | tail -1; ip netns exec a ping -c 2 -W 2 10.9.0.3 >/dev/null; P "a to b by the bridge" $?
G=http://10.0.2.2:8132/w.sh
ip netns exec a curl -s -m 4 -o /dev/null $G; [ $? != 0 ]; P "no way out before" $?
echo 1 > /proc/sys/net/ipv4/ip_forward; P ip_forward $?
printf 'default forward drop\nmasquerade from 10.9.0.0/24\nforward tcp 8080-8081 to 10.9.0.3:5201\n' > /proc/net/nat; P rules $?
ip netns exec a curl -s -m 8 -o /dev/null $G; P "out by masquerade" $?
ip netns exec a ping -c 2 -W 2 10.0.2.2 >/dev/null; P "ping out" $?
ip netns exec b iperf3 -s -D >/dev/null 2>&1; sleep 1
iperf3 -c 10.9.0.3 -t 3 -f m | tail -3 | head -1
ip netns exec a iperf3 -c 10.9.0.3 -t 3 -f m | tail -3 | head -1
iperf3 -c 127.0.0.1 -p 8080 -t 2 -f m >/tmp/o; P "published port from here" $?; tail -3 /tmp/o | head -1
ip netns exec a iperf3 -c 10.9.0.1 -p 8080 -t 2 -f m >/tmp/o; P "published port from a neighbour" $?; tail -3 /tmp/o | head -1
cat /proc/net/nat
ip netns del a; sleep 1; ip link show va >/dev/null 2>&1; [ $? != 0 ]; P "the cable goes with its network" $?
pkill iperf3; sleep 1; ip netns del b; ip link del br0; P "bridge del" $?
ip -br link; ls /sys/class/net; dmesg | tail -3
