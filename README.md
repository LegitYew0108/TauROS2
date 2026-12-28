# TauROS2

Multi-transport ROS 2 communication library for **Tauri v2** applications (Rust plugin + TypeScript frontend SDK).

> **Status**: Planning / Repository initialized. Implementation is in progress.

## Overview

TauROS2 enables building ROS 2 desktop applications with Tauri v2 while letting you:

- **Write frontend-only ROS 2 apps** using a Zod-like TypeScript Schema DSL for standard and custom messages (with automatic TypeScript type inference, XCDR1/JSON codecs, and REP-2016 `RIHS01` type hash calculation).
- **Switch communication transports via configuration**:
  - `rmw_zenoh_cpp` compatible transport (ROS 2 Humble `TypeHashNotSupported` and Iron/Jazzy+ `RIHS01`)
  - `zenoh-bridge-ros2dds` compatible transport
  - Rust-side WebSocket transport (`rosbridge_suite`, planned)
- **Extend in Rust when needed** by accessing the same managed session and transport layer directly via Tauri's `AppHandle` extension API for high-frequency or low-latency tasks.

## License

[MIT](./LICENSE)
