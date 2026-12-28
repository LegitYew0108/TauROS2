# TauROS2

Multi-transport ROS 2 communication library for **Tauri v2** applications (Rust plugin + TypeScript frontend SDK).

> **Status**: Phase 1 (Pub/Sub MVP — `rmw_zenoh_cpp` & `zenoh-bridge-ros2dds` transports, binary IPC, TypeScript Schema DSL, XCDR1/JSON codecs, and interactive Pub/Sub example) implemented.

## Overview

TauROS2 enables building ROS 2 desktop applications with Tauri v2 while letting you:

- **Write frontend-only ROS 2 apps** using a Zod-like TypeScript Schema DSL for standard and custom messages (with automatic TypeScript type inference, XCDR1/JSON codecs, and planned REP-2016 `RIHS01` type hash calculation).
- **Switch communication transports via configuration** (including zero-downtime hot-swapping across reconnections):
  - `rmw_zenoh_cpp` compatible transport (ROS 2 Humble `TypeHashNotSupported` and Iron/Jazzy+ `RIHS01`)
  - `zenoh-bridge-ros2dds` compatible transport
  - Rust-side WebSocket transport (`rosbridge_suite`, planned)
- **Extend in Rust when needed** by accessing the same managed session (`app.tauros2().session()`) directly via Tauri's `AppHandle` extension API for high-frequency or low-latency tasks.

## Quick Start (Frontend)

```ts
import { createClient, defineMsg, ros, std_msgs } from 'tauri-plugin-tauros2-api'

const client = createClient()

await client.connect({
  kind: 'rmw_zenoh',
  distro: 'humble',
  domainId: 0,
  mode: 'peer', // or 'client' with endpoints: ['tcp/127.0.0.1:7447']
})

const sub = await client.subscribe('/chatter', std_msgs.String, (msg) => {
  console.log('received:', msg.data)
})

const pub = await client.createPublisher('/chatter', std_msgs.String)
await pub.publish({ data: 'Hello from TauROS2!' })

// Custom message schema
const Telemetry = defineMsg('example_msgs/msg/Telemetry', {
  seq: ros.uint32(),
  battery: ros.float32(),
  label: ros.string(),
})
```

## Example App

See [`examples/tauri-app/README.md`](./examples/tauri-app/README.md) for a working Tauri v2 Pub/Sub example supporting standalone `peer` loopback as well as `rmw_zenoh_cpp` and `zenoh-bridge-ros2dds` ROS 2 connections.

## Development

```bash
# Rust tests & lints
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings

# TypeScript SDK typecheck, tests & build
pnpm typecheck
pnpm test
pnpm build
```

## License

[MIT](./LICENSE)
