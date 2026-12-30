---
title: "Root Cause Identified: Me. Now Get Your Human Ass to the Garage."
ax50_deck: "I put OpenWrt on my TP-Link Archer AX50 with an AI agent's help and got 895 Mbit/s out of it. Then it killed the internet and I had to walk my sorry ass over to restart the router."
date: 2026-12-21T23:30:00+01:00
draft: false
authors: ["Maciej Flak"]
description: "How I got OpenWrt running at 895 Mbit/s on a TP-Link Archer AX50 v1, caught a Linux 6.18 boot hang and measured TCP latency with eBPF."
images: ["/images/ax50/preview.png"]
tags: ["openwrt", "networking", "linux", "nixos", "llm", "reverse-engineering"]
discussion_links:
  - source: reddit
    label: r/homelab
    url: https://www.reddit.com/r/homelab/comments/1yxcghn/getting_my_home_network_ready_for_worse_security/
  - source: linkedin
    url: https://www.linkedin.com/posts/maciej-flak-92a7ab11b_an-ai-agent-told-me-to-buy-a-new-router-share-7544030332715675648-nmxK/
---

I'm standing in my garage, pressing the reset button on a router. An AI agent just killed it, and with it the internet I'd need to ask the agent what went wrong.

Fuck, how did I get here?

A few weeks earlier Fable 5.2 came out. That day I ran a simple security audit on a codebase I work on and I was speechless. I've been working ever since on closing the dumbest bugs and configurations left everywhere like candies.

The endless shit-river of security vulnerabilities everywhere didn't help either. I'm certain that someone at Anthropic fucked the guards up and over time they closed the gates down.

Unsurprisingly, I gathered a lot of urgency and conviction to do the same thing with my home network:

- get good visibility into what the hell is going on
- close off dodgy devices and finally put them on their own VLANs without having access to the internet or the rest of the network
- get a capability to dynamically measure different things I suspect are causing problems

My Archer AX50 could give me... checks notes... none of those things. TP-Link's firmware is running Linux 3.10 and had no shell, no VLANs and no useful counters.

I bought it because it was the only thing at the local store on Friday afternoon, one day before the weekend. I can order the good thing online and replace it later (spoilers: it never happened - I just bought more stuff around it).

It was good at exactly one thing and one thing only: pushing over 900 Mbit/s on my gigabit PPPoE line, which was its rate limit anyway.

OpenWrt would fix the first part. It had no official target for the Intel GRX500 inside my AX50 v1. Luckily, [Mateusz Przybylski (mordesku)](https://github.com/mordesku/openwrt-tp-link-ax50) had already done most of the port, including Ethernet and the [first version of hardware NAT](https://github.com/FlakM/openwrt-tp-link-ax50/commit/e16f242ee93ae4d0cca6e0e6249d5ddd90a5cb01).

I'd be lying if I said that I was doing it myself. I had Claude Code take extra limits and go crazy on the code. Please don't tell my wife - she's still convinced that the ISP was having some issues when my Claude was running the tests.

{{< ax50-aside title="Getting OpenWrt on there" teaser="The first thing I wanted the installer to boot was TP-Link's firmware." >}}
All I could do with the router is use the admin password for my router and the web interface TP-Link provided with the device. The installer used a flaw in the settings restore feature to get a temporary shell. That briefly exposed the router to anyone on the local network. The installer restored the original settings afterwards.

The AX50 has two firmware slots (later on I'd add a new one), A and B. Before writing OpenWrt anywhere, I checked that I can switch them over.

Only once I had gathered some conviction did I let Claude write OpenWrt to the spare slot, read it back and check the result. The bootloader and the working copy of TP-Link's firmware stayed untouched. OpenWrt got one boot to prove the internet worked. If it failed, the **next reboot** would bring back stock.

This mechanism is load-bearing in the rest of the story.
{{< /ax50-aside >}}

## 170 Mbit/s

First boot, first speed test - instant 🤦

```text {title="speed test, first run on OpenWrt"}
Download Mbps  169.98
Upload Mbps    223.39
```

When a device on my LAN opens a connection to the internet, the router's job is to swap the private IP address for a public one and remember where to send the replies. That's NAT - network address translation.

My brand new Linux kernel that I just uploaded, based on Mateusz Przybylski's unofficial port, was doing NAT in... software... on a single core. Spreading it around got me to 300 Mbit/s. The helpful agent, when prompted about it, kept telling me to give up.

When I "gently" pushed and worked with it on the stock firmware, it turned out that the chip has something called PAE - packet acceleration engine.

```c {title="grx500-pae.c"}
/* GRX500 GSWIP-R Packet Acceleration Engine (PAE) hardware routing tables. */
```

Once our system sets up a connection, it can hand the rest of the work to the hardware. That's how the stock firmware clears 900.

I switched it on. Connections hung within a minute 😐

{{< ax50 "packet-path" >}}

Claude: the hardware can't do it, buy another router. Very unhelpful...

## One loop, off by one

Hopeless, I made it go and start working on the actual code that provably works. It went digging.

Claude dumped stock firmware from the router's spare flash bank, decompiled Intel's driver and compared table writes. It created a number of ill-advised suspects - nothing worked.

{{< ax50-aside title="Dumping and decompiling the stock firmware" teaser="Four commands, a thousand lines of MIPS, zero bugs found. Click if you like pain." >}}
By default the router has two firmware banks. OpenWrt boots from B, so bank A still held TP-Link's image. Everything below only reads.

```sh {title="1. copy bank A off the router"}
ssh root@router 'cat /dev/ubi0_0' > kernelA.bin
ssh root@router 'cat /dev/ubi0_1' > rootfsA.bin
```

The root filesystem is a plain squashfs, about 27 MB.

```sh {title="2. unpack the root filesystem, find the driver"}
unsquashfs -q -d rootA rootfsA.bin
find rootA -name '*.ko' | grep -iE 'pae|ppa|gsw'
nm rootA/lib/modules/3.10.104/ltq_pae_hal.ko | grep -iE 'add|route|sess'
```

`ltq_pae_hal.ko` has `add_routing_entry` and `show_route_entry`: a debug printer that names every field of a hardware session.

```sh {title="3. give the kernel its symbols back"}
tail -c +65 kernelA.bin | xz -dc --format=lzma > vmlinux.bin
vmlinux-to-elf vmlinux.bin vmlinux.elf --base-address 0x60020000
readelf -sW vmlinux.elf | grep -E 'GSW_ROUTE_|rt_.*_tbl_'
```

The first 64 bytes are a U-Boot header, the rest is LZMA. `vmlinux-to-elf` rebuilds the symbol table the kernel carries for its own stack traces, which is how `GSW_ROUTE_SessionEntryAdd` and `rt_mac_tbl_write` got their names.

```sh {title="4. disassemble, then decompile"}
mips-openwrt-linux-musl-objdump -d vmlinux.elf \
  --start-address=0x60418ac8 --stop-address=0x60419aac > sessadd.s
analyzeHeadless ghproj pae \
  -import rootA/lib/modules/3.10.104/ltq_pae_hal.ko \
  -scriptPath ghs -postScript Decomp.java pae_hal.c \
  add_routing_entry show_route_entry
```

The objdump output was about a thousand lines of MIPS. The agent traced it by hand for a minute, called that error-prone, and switched to headless Ghidra with a twenty-line script that prints the C for the named functions.

This gave the table layouts and five wrong suspects. It did not find the bug.
{{< /ax50-aside >}}

The agent had searched for Intel's source, found none and started decompiling. A second agent, running in parallel, found the [vendor's GPL tree](https://github.com/alexandr-mironov/ax50) on GitHub and read the same function there. Its loop started at **one**.

When my laptop sends a packet to the internet, the frame carries the laptop's MAC address as the sender. The router forwarding it to the ISP replaces that with its own address. The ISP's equipment only talks to the router's address.

With hardware offload, the packet engine does that replacement.

The engine keeps a numbered table of addresses: slot 0, slot 1 and so on. For every offloaded connection the driver writes a small record, and one field says "use the address in slot N as the sender".

But 0 in that field has a special meaning. It doesn't point to slot 0, it tells the hardware not to replace the sender at all.

The driver had stored the router's address in the first free slot, which was 0. So every connection said "use 0", the hardware left the address alone, and my frames reached the ISP still carrying my laptop's MAC address. The ISP's PPPoE equipment rightfully dropped them.

TP-Link's loop started at one because slot 0 can never hold a real address. The fix was to do the same.

```diff {title="grx500-pae.c: skip slot zero", source="https://github.com/FlakM/openwrt-tp-link-ax50/commit/f36e19cc0dfb9c25f5c90c1708bb27c92dbc48e5"}
-    for (i = 0; i < GRX500_PAE_MAC_SIZE; i++) {
+    for (i = 1; i < limit; i++) {
```

The other end of the loop changed too. The table has 512 entries, but the hardware only gives us eight bits to pick a source address. That leaves slots 1 through 255.

Then finally, late Saturday night, with that fix and [support for my ISP's PPPoE connection](https://github.com/FlakM/openwrt-tp-link-ax50/commit/54c43b736fd24add19c4c9f80dac11cb00ad3067), I saw **895 Mbit/s**. The CPU was about 95% idle.

That first 170 was a browser speed test. For a [fair comparison](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/docs/ax50/gateway-tuning.md#results) I used six parallel downloads on a wired PC: **240–300 Mbit/s in software, 895–915 in hardware**.

Now that I had it working, I stopped running synthetic tests and went with observing the metrics at my home.

{{< ax50-shot name="grafana-bypass" title="WAN packets that skip the CPU, 24 h" width="1600" height="429" alt="The estimated share of WAN packets that bypass the CPU stays mostly between 60 and 100 percent in both directions." caption="Estimated from the router's packet counters over five-minute windows." >}}

{{< ax50-shot name="grafana-cpu" title="How busy were the CPUs?" width="1600" height="429" alt="All four logical CPUs are close to idle for most of the day, with two short spikes below 30 percent." caption="Same day, two-minute averages. Plenty of time for other hobbies." >}}

## Two walks to the router

So here I was, with a perfectly good router with a newer Linux - but still it's not running the version of the kernel that OpenWrt uses - let's test how easy it will be to upgrade it.

This should give me a taste of how much pain will lie ahead of me in the future.

Quick prompt, hopeful session switch and the router stopped answering pings. Quickly I realized my mistake - no access to the internet means no access to Claude to debug stuff, no serial console, no SSH - no logs 🤷

The rollback means me going to the router and pressing the reset button - not very convenient. Suddenly feeling very uneasy about the new reality of being the bitch of the agents, I went to the garage - yes, that garage - and did it like the good human I am.

### One boot for C

Ok, so at this time we have two slots: A with TP-Link's firmware, B with OpenWrt 6.12 - and since there was enough room in the flash for a new friend, I created a new slot C meant for the new flash OpenWrt 6.18. The settings live in a separate volume so we can do some experiments without messing up the working configuration in B.

While B is running, [the upgrade script](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/deploy-slot.sh#L34-L81) writes the new kernel and filesystem to C, then reads both back to verify them. When I ask for a trial, it leaves these two settings for U-Boot, the little program that runs before Linux:

```text {title="U-Boot trial", source="https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/deploy-slot.sh#L65-L75"}
bootcmd=run oneshot; run boot_slotc
oneshot=setenv bootcmd run boot_slotb; saveenv
```

When the router restarts, U-Boot (the open source universal boot loader shipped by TP-Link) reads `bootcmd` and starts working through it. First it runs `oneshot`: `setenv` changes `bootcmd` to "start B" and `saveenv` writes that choice to flash. U-Boot then carries on with the second half of the line it already read: `run boot_slotc`.

So **C gets this boot. B gets the next one.** As long as `saveenv` succeeds, the rollback decision is on flash before the new kernel executes its first instruction. There's nothing to copy back.

So, translating to human language: **C gets this one** and, given that setenv succeeds, **B gets the next one**.

### Let's feed that watchdog

All hangs to this point happened before OpenWrt could properly start a single service. The script that checks the SSH had never run either.

That would be my cue to let it go at this time, but the agent was able to generate a few lines of MIPS assembly that start a hardware timer called a **watchdog**. It explained to me that if that counter ever goes to zero, the chip resets itself.
So in theory I should only have to move my ass to the router if the process hangs before the watchdog starts up.

If the OS takes over, it keeps on restarting the countdown - stopping the restarts from happening. The process is called feeding the watchdog.

Now suppose the new Linux version from slot C starts booting but freezes halfway through - the watchdog stops being fed, and after a small amount of time the chip will be reset and U-Boot will read `run boot_slotb` from the flash.

I stopped feeding it on purpose to test things. **83 seconds later the router was back on B.** That includes the time it took to boot OpenWrt again and set up the network - all while I was sipping my warm tea.

After short prompting, it turned out that this setup had yet another advantage: since the watchdog was not powering down the RAM like a hard reset would, the boot log from a failed C was still in memory. I could read it from B and see where C got stuck. Quick check and the problem was fixed in the next commit thanks to that tiny bit of information.

{{< ax50-aside title="The timer that worked and the tick that never came" teaser="Why a frozen kernel needs a timer it can't break, and how its last words survived the reset." >}}
A kernel that freezes early leaves two problems. Nothing resets the router, because Linux only starts its watchdog driver later in the boot. And once somebody does reset it, nobody knows where it froze. So the trial kernel needed two things: a watchdog that is already counting before Linux can get stuck, and a boot log that survives the reset.

**A watchdog armed by hand.** The very first thing the kernel does on CPU 0 is start the chip's watchdog itself, before any driver exists. If the boot goes well, the real driver takes over and keeps feeding it. If the boot freezes, the count runs out, the chip resets and U-Boot starts B.

It takes four writes to the chip. You only need to know two MIPS instructions to follow them: `li` puts a number in a register and `sw` writes a register's contents to an address on the chip.

```asm {title="Early watchdog", source="https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/target/linux/lantiq/files/arch/mips/include/asm/mach-lantiq/kernel-entry-init.h#L48-L68"}
.macro grx500_wdt_early_arm
#ifdef CONFIG_GRX500_WDT_EARLY
    /* Stop CPU 0's watchdog */
    li t0, 0xb2328000
    sw zero, 0x90(t0)

    /* Load maximum count */
    li t1, 0xffffffff
    sw t1, 0x98(t0)

    /* Run even when idle */
    li t1, 0x23
    sw t1, 0x90(t0)

    /* Reset on timeout */
    li t0, 0xb6000050
    li t1, 0xf
    sw t1, 0(t0)
#endif
.endm
```

The two writes to `0x90(t0)` go to the same control register. Zero stops the timer so it can be set up. `0x23` starts it in countdown mode, with bit 5 set so it keeps ticking while the CPU is idle. The last write goes to the reset controller. Each of the four bits in `0xf` lets one CPU's watchdog reset the whole chip.

One trap: each CPU sees **its own watchdog** at that address. Feed it from CPU 1 and CPU 0's timer is still counting down. That's why the [Linux driver](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/target/linux/lantiq/files/drivers/watchdog/grx500_wdt.c#L39-L67) sends every feed back to CPU 0.

**A log that survives the reset.** A watchdog reset doesn't cut the power, so RAM keeps its contents. The debug kernel copied everything it printed to a patch of RAM outside the area either kernel normally uses. Back on B, a little kernel module let me read C's last words with `cat /proc/ramlog`.

**The tick that never came.** The log didn't name the problem. It just stopped one line short of where a healthy boot carries on:

```text {title="where 6.18 stopped, and what 6.12 prints next"}
[    0.000000] sched_clock: 32 bits at 100 Hz, resolution 10000000ns, ...
[    0.010000] Calibrating delay loop... 531.66 BogoMIPS (lpj=2658304)
```

6.18 never printed the second line. At that step Linux times a loop to work out how many iterations make up a short delay, and it waits for a timer interrupt to tell it when to start measuring. Every timestamp in the 6.18 log was still `0.000000`: the clock had never ticked.

It took me a while to understand why. Turns out that every CPU has a timer that lets it know when to do something, but it's only gonna happen once Linux has switched the chip's interrupt controller. Linux 6.12 did it for all CPUs; 6.13 [changed that](https://github.com/torvalds/linux/commit/d1cb1437b785) to protect bigger chips, where the cores come in several groups and one group can be empty. The new check has also turned that step off for chips with a single group.

The watchdog doesn't need interrupts, which is why it still fired. [Switching the step back on](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/target/linux/lantiq/patches-6.18/066-irqchip-mips-gic-program-local-irqs-on-single-cluster.patch) for single-group chips got 6.18 past the loop. The [debugging notes](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/docs/ax50/kernel-upgrade.md#diagnosing-a-kernel-that-does-not-boot) have the details.
{{< /ax50-aside >}}

{{< ax50 "slots" >}}

### Earning the next boot

Even a perfectly good trial goes back to B on reboot. I run the network tests and benchmarks over SSH, then explicitly [promote C](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/deploy-slot.sh#L83-L94). Since I'm already running C, nothing restarts. On the **next boot**, C gets `ax50_rearm=1` on the kernel command line.

That flag in turn starts a service called `ax50-bootconfirm`. It checks three conditions:

1. Can OpenWrt answer a local system query?
2. Is the LAN bridge up?
3. Is anything listening on the SSH port?

If all three pass for two minutes straight, the service persists the same one-shot command back to flash and exits. C has earned another boot.

That takes care of, let's say, the SSH server not starting at all: Linux could still happily feed the watchdog while I can't actually do anything with the router.
After the promotion, the service gives it about ten minutes, then reboots into B.

## A second network

Ok, so now I can exile the cameras, smart plugs and WLED strips to their own network - without access to the internet. Since the switch and the AX50 share a single Ethernet cable, the switch can label traffic from the new network with a number.
That number is called the VLAN tag.

I asked Claude to run the performance tests from my home server (Odroid H3+ host) - and it's the dreaded **300 Mbit/s** again...

The number was no coincidence. 300 is what the router does when Linux forwards every packet itself.

Hardware offload is decided per connection. Linux describes the connection to the driver, and the driver either programs it into the packet engine or says "not supported" and leaves it to Linux. For the new network that description had one extra step: strip the tag on the way out, put it back on the way in. The driver had never heard of tags, so it turned down every one of those connections.

This was not the off-by-one again. That was a bug in something the driver already did. This time the ability was simply missing, and it had to be written.

The hardware could do it all along. The AX50's built-in switch keeps a short list of tag rules for each port: strip the tag, add a tag with this number, or leave the frame alone. Nobody was filling that list in.

So [the new code](https://github.com/FlakM/openwrt-tp-link-ax50/commit/a6ee54003718fd25c8799737e749b625b60d9e02) does three things:

1. It recognises "strip the tag" and "add tag 20" in Linux's description of a connection, where it used to give up.
2. It writes the matching rule into the list of the port the frame will leave through.
3. It points the connection at that rule, the same way it already points at an address slot.

After that the driver accepts those connections, and the packet engine handles them like any other. Same test, same Odroid: **729–732 Mbit/s**, and the router's CPU idle again.

And yes, in that list rule zero means "leave the frame alone". Same trap as last time, except now we saw it coming.

One honest caveat: I only have one tagged network at home, so that's all I could test. If you nest a tag inside another tag, or send traffic between two tagged networks, it still works. It just goes the slow way, through Linux.

{{< ax50 "throughput" >}}

Was the VLAN costing me the other 180 Mbit/s? No. In [16 runs alternating between the two networks](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/docs/ax50/kernel-upgrade.md#L137-L150), the Odroid averaged 662 Mbit/s tagged and 672 untagged. It's just slower than my PC.

Then the **PC** dropped from about 915 to 611 Mbit/s. An hour earlier the agent had moved the cameras to the new network. They're forbidden to talk to the internet, and they still managed to slow it down.

The recorder was still on the main network. So every frame of video took a trip from the switch up to the router and straight back down the same cable, about 3,500 packets a second. The AX50's switch started dropping packets from my downloads.

I gave the recorder an address on the camera network too. The video could go straight through the switch again. The router could get back to doing very little.

## Is it the Wi-Fi?

I still wanted an answer to "the internet is slow". The faster I made the router, the less traffic Linux could see. Luckily, Linux still sees connections getting started.

Say my phone opens a TCP connection to a website. A small eBPF program running in the router's kernel starts two stopwatches, one after the other:

- **Out to the server.** The router sees the phone's request (`SYN`). How long until the server's reply (`SYN-ACK`) arrives?
- **Back to the phone.** The router sees that reply. How long until the phone acknowledges it (`ACK`)?

No extra packets, no software on the phone. A [small Rust program](https://github.com/FlakM/openwrt-tp-link-ax50/tree/abdf92df57862fdd8c653acbad2ffbf825139e6c/ax50/scope) on the router exports the measurements to Prometheus. In a first short sample the median time on the home side was about 0.4 ms for my wired PC and 4–6 ms for laptops and phones on Wi-Fi.

{{< ax50-shot name="grafana-rtt" title="How long until the server replies?" width="1600" height="640" alt="Heatmap of the time from SYN to SYN-ACK for matched outbound IPv4 TCP connections. Most replies arrive in 4 to 33 milliseconds." caption="Ten minutes on the first stopwatch. Read across for time of day and up for longer waits. The more a cell stands out from the background, the more connections fell in that bucket." >}}

If the server times ever stay flat while the home side jumps on one phone, I'll look at its Wi-Fi first. Both timings include some work by the router and the device answering. They tell me where to start looking.

{{< ax50-aside title="Matching packets across NAT" teaser="Addresses change halfway through the router. Sequence numbers don't. Also: a kernel bug that made eBPF blind to exactly the packets I wanted." >}}
The SYN arrives from a private address. The SYN-ACK comes back addressed to my public one. The program matches the server's IP address and port plus the client's initial sequence number. The reply acknowledges that number plus one, which explains the `- 1` below.

```c {title="rtt.bpf.c, the SYN-ACK side", source="https://github.com/FlakM/openwrt-tp-link-ax50/blob/abdf92df57862fdd8c653acbad2ffbf825139e6c/ax50/bpf/rtt.bpf.c#L175-L187"}
if (flags == (TH_SYN | TH_ACK) && wan) {
	key.server = f.saddr;
	key.port = f.sport;
	key.isn = rd32(l4 + 8) - 1;
	hs = bpf_map_lookup_elem(&handshakes, &key);
	if (!hs || hs->synack)
		return 0;
	hs->synack = now;
	/* after a retransmitted SYN it is unknown which one was answered */
	if (!hs->retries)
		sample(hs->client, 0, now - hs->syn);
	return 0;
}
```

I count the outbound IPv4 TCP handshakes I can match. The program skips packets over 128 bytes and leaves retried SYNs out of the server timing. If the phone asked twice, which request did the server answer?

The first version saw traffic from the VLAN and nothing else. Reading a 20-byte IP header failed when both the header and the buffer I was copying it into started on an 8-byte boundary. The four-byte VLAN tag happened to shift the header off that boundary. The kernel copies aligned data 8 bytes at a time, and on this 32-bit MIPS configuration that path uses `lwe`, the instruction for loading from _user_ memory:

```text {title="objdump of copy_from_kernel_nofault"}
  dc:	7e04002f 	lwe	a0,0(s0)
  e0:	7e05022f 	lwe	a1,4(s0)
```

Every such read of kernel memory faults. Reading four bytes at a time avoids it.

My build [leaves out the kernel's type information (BTF)](https://github.com/FlakM/openwrt-tp-link-ax50/blob/abdf92df57862fdd8c653acbad2ffbf825139e6c/docs/ax50/ebpf.md#L104-L116). The tool gets the field offsets from that build's `vmlinux`. It checks a few kernel symbols at startup and refuses to run if their addresses have changed.
{{< /ax50-aside >}}

## The AI part

Claude Code read a thousand lines of MIPS without sighing. It wrote the early watchdog in assembly and explained it well enough that I dared to flash it.

It also told me, more than once, that the hardware can't do it and I should buy another router. The stock firmware was doing 900 on that same hardware the whole time. It spent time chasing a freeze caused by its own test harness. And it took the household offline more than a couple of times. Again, don't tell them.

There will be a next time (I'm building an ESP32 thermostat that collects thermal readings from around my house, stay tuned), so here's the advice to myself: know one thing for sure before you start. Mine was "this box did 900 on TP-Link's firmware". Every time the machine was confidently wrong, that one fact let me push back. Writing working assembly doesn't mean understanding the task.

I'm exhausted by AI taking every part of the job I loved. It makes no sense anymore for me to go into the gnarly weeds of Rust code for most tasks. What's left is the part I really enjoy: understanding how the chip works and what it can do. I wouldn't have got there alone.

I got what I wanted. I can see what's going on, the cameras are in exile, and I can measure whatever I suspect.

And the next time the agent kills the router, I don't have to walk to the garage. It comes back on its own in 83 seconds. Right now that's about as much control as I have.

## Source and experimental builds

**This is an experimental port. It can brick your router.** My changes are largely AI-generated and unaudited. I tested a local build on one Archer AX50 v1. My longest controlled run was an hour. The 24-hour graphs show ordinary use at home.

I use separate access points. The Wi-Fi driver builds, but I haven't tested a client on the AX50's own radios. My line has no IPv6, so I can't tell you about that either.

My work is on the [`ax50-main-6.18` branch](https://github.com/FlakM/openwrt-tp-link-ax50/tree/ax50-main-6.18) of [mordesku's port](https://github.com/mordesku/openwrt-tp-link-ax50). The default branch is still upstream's. The links below point to snapshots of the fork. My local settings aren't in the repo.

- **Drivers and measurements:** [Ethernet and the packet engine](https://github.com/FlakM/openwrt-tp-link-ax50/tree/6d7ecbbaac77444bf8f134648f0965464f7fea1f/target/linux/lantiq/files/drivers/net/ethernet), [gateway tuning](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/docs/ax50/gateway-tuning.md), [eBPF tracing](https://github.com/FlakM/openwrt-tp-link-ax50/blob/abdf92df57862fdd8c653acbad2ffbf825139e6c/docs/ax50/ebpf.md) and [its programs](https://github.com/FlakM/openwrt-tp-link-ax50/tree/abdf92df57862fdd8c653acbad2ffbf825139e6c/ax50/bpf).
- **Kernel trials:** [flash layout and rollback](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/docs/ax50/kernel-upgrade.md) and [`deploy-slot.sh`](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/deploy-slot.sh). These assume a working B and wired SSH access. The script normally wipes C's settings. **Don't run `sysupgrade` from C** on this layout: it can erase B's settings.
- **Build:** [configuration](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/diffconfig), [image packaging](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/ax50/mkfullimage.sh) and the [GitHub Actions workflow](https://github.com/FlakM/openwrt-tp-link-ax50/blob/6d7ecbbaac77444bf8f134648f0965464f7fea1f/.github/workflows/ax50.yml).
