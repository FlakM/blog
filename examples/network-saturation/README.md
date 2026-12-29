# Network saturation lab

One Rust binary acts as both ends of the experiment. The server sends tiny probe
replies and optional bulk streams through the same 20 Mbit/s TBF queue.

Create a network namespace and connect it to the host with a `veth` pair:

```bash
sudo ip netns add server
sudo ip link add client type veth peer name server netns server
sudo ip address add 10.0.0.1/24 dev client
sudo ip link set client up
sudo ip -n server address add 10.0.0.2/24 dev server
sudo ip -n server link set server up
```

Limit traffic leaving the server to 20 Mbit/s:

```bash
sudo ip netns exec server tc qdisc add dev server root \
  tbf rate 20mbit burst 32kb limit 64kb
```

Build the binary:

```bash
cargo build --release
```

Start the server inside its network namespace:

```bash
sudo ip netns exec server \
  ./target/release/network-saturation server 10.0.0.2:9000
```

Measure the idle link from another terminal:

```bash
./target/release/network-saturation client 10.0.0.2:9000
```

Then let four bulk streams share the link with the latency probes:

```bash
./target/release/network-saturation client 10.0.0.2:9000 --bulk 4
```

Inspect the queue:

```bash
sudo ip netns exec server tc -s qdisc show dev server
```

Stop the server with `Ctrl-C`, then remove the namespace:

```bash
sudo ip netns del server
```
