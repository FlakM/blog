---
title: "Hire me"
layout: "hire"
description: "Maciek Flak is a Rust software engineer from Poland who builds, debugs and operates critical backend services. Open to remote roles."
eyebrow: "Rust software engineer · Gliwice, Poland · Remote"
lede:
  - "I'm Maciek Flak, a Rust software engineer from Poland. I build and operate networked, critical backend services, and I'm good at debugging the hard problems that come with them."
  - "I'm open to remote roles on challenging projects that have a positive impact."
strengths:
  - title: "Rust backends"
    text: "Critical, heavy-traffic web services in Rust, serving terabytes of data with the lowest latency possible."
  - title: "Debugging hard problems"
    text: "I once chased a memory leak with eBPF, heaptrack and jemalloc profiling until it turned out to be a misread Kubernetes metric."
  - title: "Observability"
    text: "I've introduced observability practices with Prometheus, OpenTelemetry and Grafana, so questions about production get answered with data."
  - title: "Systems performance"
    text: "I've reduced latency on critical paths, and I reach for perf, bpftrace and heap profilers to see where the time and memory go."
  - title: "CI/CD and delivery"
    text: "I shorten feedback loops: redesigned CI/CD pipelines with a shift-left approach and migrated services to Kubernetes with zero downtime."
  - title: "Linux and NixOS"
    text: "This site runs on a NixOS host on Hetzner that I provision, deploy and harden myself. Every step is written up."
evidence:
  - page: "/posts/phantom_leak"
    label: "Debugging"
    text: "A Rust service on Kubernetes that seemed to leak memory, traced with eBPF, heaptrack and jemalloc profiling."
  - page: "/posts/sqlx_caches_til"
    label: "Rust, Postgres"
    text: "Tracing the Postgres wire protocol with bpftrace to see what SQLx's statement cache does under the hood."
  - page: "/posts/observability/cpu_usage"
    label: "Performance"
    text: "CPU analysis on Linux with vmstat, mpstat, perf and eBPF tools, against a Rust program written to generate the load."
  - page: "/series/simple-personal-blog"
    label: "Operations"
    text: "Building, deploying and hardening this site with NixOS, Hetzner, Tailscale and systemd."
experience:
  - years: "2023 – 2025"
    role: "Rust Software Engineer"
    company: "Modivo"
    text: "Led backend development for mission-critical Rust services. Reduced latency on critical paths, introduced observability, redesigned CI/CD and migrated services to Kubernetes with zero downtime."
  - years: "2023"
    role: "Scala Software Engineer"
    company: "Flo Health"
    text: "High-traffic Scala services on AWS in a polyglot system serving millions of active users. Built shared Rust libraries for privacy features, with bindings for platform-specific languages."
  - years: "2019 – 2023"
    role: "Scala Software Engineer"
    company: "Ravenetics"
    text: "Architected and built an AI chat agent system from the ground up, including a custom programming language for the chatbots, real-time services and persistence on PostgreSQL and CockroachDB. Worked with customers on deployments."
  - years: "2015 – 2019"
    role: "Software Engineer & IT designer"
    company: "ING Bank"
    text: "Contributed to the migration of the core banking system for card payments. Built internal monitoring tools and DevOps practices."
education: "Master's degree in Computer Science and a Bachelor's degree in Finance and Accounting, University of Economics in Katowice."
---

- **Measure, then change.** I would rather prove what a system does than guess. Most posts on this blog are me doing exactly that.
- **Short feedback loops.** Checks that run early, and CI fast enough that people use it.
- **Software that lasts.** High quality, reliable, on time and easy to maintain. Technical debt is work to be done, so I do it.
- **Open communication.** Written down where possible, and paired with a healthy work-life balance.

Away from work I'm a husband and dad, and I spend my spare time on gravel cycling, self-hosting and embedded toys on the RP2040.
