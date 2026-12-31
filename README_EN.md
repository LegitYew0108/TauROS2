# TauROS2

[日本語](./README.md) | **English**

> 日本語版のドキュメントは [README.md](./README.md) をご覧ください。

A multi-transport ROS 2 communication library for building cross-platform ROS 2 GUI applications with **Tauri v2** (Rust plugin + TypeScript frontend SDK).

> [!WARNING]
> **Development Version Notice**
>
> TauROS2 is currently in an **early development stage (v0.1.0 / incomplete)**. Only Phase 1 Pub/Sub MVP features are implemented so far; Services, Actions, Parameters, TF2, automatic `RIHS01` type hash calculation, and the WebSocket transport are not yet implemented. Breaking changes to APIs and internal structures may occur in future releases. It is not yet recommended for production use.

---

## Project Purpose

TauROS2 aims to provide a **lightweight, cross-platform foundation for efficiently building ROS 2 GUI applications** on top of Tauri v2.

- **Frontend-only ROS 2 communication (TypeScript)**:
  Define both standard and custom ROS 2 messages directly in TypeScript using a Zod-like Schema DSL (`defineMsg()` / `ros.*`). Static TypeScript type inference and built-in XCDR1 / JSON codecs remove the need for external code generation or rebuilding Rust whenever message definitions change.
- **Configuration-driven transport switching**:
  Unify `rmw_zenoh_cpp`-compatible, `zenoh-bridge-ros2dds`-compatible, and future Rust-side WebSocket (`rosbridge_suite`) transports behind a single abstraction so you can switch backends via configuration alone.
- **Direct Rust-side extensibility when needed**:
  For high-frequency, low-latency, or native processing, you can directly access and extend the exact same managed session and entity registry from Rust via Tauri's `app.tauros2().session()` extension API.

---

## Getting Started (How to Build & Use)

TauROS2 has **not yet been published** to crates.io or npm. For now, clone the Git repository locally and reference it via local paths.

### Prerequisites

- **Rust**: `1.92` or newer (Rust Edition 2024)
- **Node.js / pnpm**: Environment with `pnpm` installed
- **Tauri v2 build prerequisites**: Platform-specific system dependencies (see [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/))

### 1. Clone the Repository and Build the SDK

```bash
git clone https://github.com/LegitYew0108/TauROS2.git
cd TauROS2

# Build the TypeScript frontend SDK (outputs to dist-js/)
pnpm install
pnpm build
```

### 2. Integrate into Your Tauri v2 App

Reference your local cloned `TauROS2` directory from an existing Tauri v2 project (or a new one created via `pnpm create tauri-app`).

#### (1) Add the Rust plugin (`src-tauri/Cargo.toml`)

```toml
[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-tauros2 = { path = "/path/to/TauROS2" }
```

#### (2) Register the plugin (`src-tauri/src/lib.rs`)

```rust
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_tauros2::init())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

#### (3) Grant plugin permissions (`src-tauri/capabilities/default.json`)

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "enables the default permissions",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "tauros2:default"
  ]
}
```

#### (4) Add the frontend SDK (`package.json`)

```json
{
  "dependencies": {
    "@tauri-apps/api": "^2.0.0",
    "tauri-plugin-tauros2-api": "file:/path/to/TauROS2"
  }
}
```

Then install dependencies in your app directory:

```bash
pnpm install
```

#### (5) Frontend Usage Example (TypeScript)

```ts
import { createClient, defineMsg, Header, ros, stdMsgs } from 'tauri-plugin-tauros2-api'

const client = createClient()

// Connect to a transport ('peer' mode works standalone for local loopback without a router)
await client.connect({
  kind: 'rmw_zenoh',
  distro: 'humble',
  domainId: 0,
  mode: 'peer', // Use 'client' with endpoints: ['tcp/127.0.0.1:7447'] for real ROS 2 routers
})

// Subscribe to a standard message (with optional rate control)
const sub = await client.createSubscriber(
  '/chatter',
  stdMsgs.String,
  (msg) => {
    console.log('received:', msg.data)
  },
  { throttleMs: 100, latestOnly: true },
)

// Publish a standard message
const pub = await client.createPublisher('/chatter', stdMsgs.String)
await pub.publish({ data: 'Hello from TauROS2!' })

// Define a custom message using the Schema DSL
const Telemetry = defineMsg('example_msgs/msg/Telemetry', {
  header: Header,
  label: ros.string(),
  values: ros.array(ros.float32()),
  flags: ros.fixedArray(ros.uint8(), 4),
})

const telemetryPub = await client.createPublisher('/tauros2/telemetry', Telemetry)
await telemetryPub.publish({
  header: { stamp: { sec: 0, nanosec: 0 }, frame_id: 'base_link' },
  label: 'arm_joint_1',
  values: [1.25, -0.5, 3.14],
  flags: [1, 0, 1, 0],
})

// Clean up when done
await pub.destroy()
await telemetryPub.destroy()
await sub.destroy()
await client.disconnect()
```

### 3. Run the Bundled Example Apps

This repository includes both a **React** example ([`examples/tauri-app-react`](./examples/tauri-app-react/README.md)) and a **Svelte** example ([`examples/tauri-app-svelte`](./examples/tauri-app-svelte/README.md)).

```bash
# 1. Build the SDK at the repository root
pnpm install
pnpm build

# 2. Launch an example app (React example; use examples/tauri-app-svelte for Svelte)
cd examples/tauri-app-react
pnpm install
pnpm tauri dev
```

- **Standalone loopback test (no ROS 2 required)**: Select `rmw_zenoh_cpp` or `zenoh-bridge-ros2dds`, set Zenoh Mode to `peer` (leave Endpoints empty), click Connect, and Subscribe / Publish on the same topic.
- **Connecting to live ROS 2**: Start `ros2 run rmw_zenoh_cpp rmw_zenohd` or `zenoh-bridge-ros2dds` on the ROS 2 side, set Mode to `client`, specify `tcp/127.0.0.1:7447` (or the target host IP) in Endpoints, and click Connect.

### 4. Development & Test Commands

```bash
# Rust tests & lints
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings

# TypeScript SDK typecheck, unit tests & build
pnpm typecheck
pnpm test
pnpm build
```

---

## Current Implementation Status

Current implementation status for ROS 2 features and core infrastructure (✅: Implemented / ❌: Not yet implemented).

### ROS 2 Feature Support

| Category | Feature | Status | Notes |
| --- | --- | :---: | --- |
| Topic | Publish / Subscribe | ✅ | XCDR1 binary transport & typed TypeScript API implemented |
| Topic | QoS profile (`Reliability` / `Durability` / `History` / `Depth`) | ✅ | Encoded into `rmw_zenoh_cpp` liveliness QoS expressions |
| Topic | Subscription rate control (`throttleMs` / `latestOnly`) | ✅ | Coalescing / throttling handled in Rust `SessionManager` |
| Service | Service Client / Service Server | ❌ | Spec & trait placeholders only (planned for Phase 3) |
| Action | Action Client / Action Server | ❌ | Not yet implemented |
| Parameter | Get / Set / Watch parameters | ❌ | Not yet implemented |
| TF2 | Transform tree subscription & lookup | ❌ | Not yet implemented |
| Graph / Discovery | Topic / Node listing API | ❌ | Only `rmw_zenoh_cpp` liveliness token declaration is implemented |
| Message Schema | TypeScript Schema DSL (custom, nested, arrays, bounded types) | ✅ | `defineMsg()` / `ros.*` implemented |
| Message Schema | Bundled standard messages | ✅ | Includes subsets of `builtin_interfaces`, `std_msgs`, `geometry_msgs`, and `sensor_msgs/Joy` |
| Message Schema | Automatic REP-2016 `RIHS01` type hash calculation | ❌ | Currently supports Humble `TypeHashNotSupported` or manual `typeHash` |

### Transport & Core Infrastructure Support

| Feature | Status | Notes |
| --- | :---: | --- |
| `rmw_zenoh_cpp` compatible (ROS 2 Humble) | ✅ | Data KeyExpr, `@ros2_lv` liveliness tokens, and 33-byte attachment |
| `rmw_zenoh_cpp` compatible (ROS 2 Iron / Jazzy+) | ✅ | Supported via `distro: 'jazzy_plus'` (requires manual `typeHash`) |
| `zenoh-bridge-ros2dds` compatible | ✅ | Supports optional `scope` prefix |
| WebSocket (`rosbridge_suite` v2) | ❌ | JSON codec & config type prepared (transport implementation pending) |
| Zero-downtime transport hot-swap & auto re-attachment | ✅ | Automatically re-attaches all Pub/Sub entities on reconnect/switch |
| Binary IPC (`InvokeBody::Raw` / `Channel<Response>`) | ✅ | Transfers raw payloads without JSON / Base64 overhead |
| Rust-side session extension (`app.tauros2().session()`) | ✅ | Shares the same `SessionManager` with the frontend |
| Mobile platforms (Android / iOS) | ❌ | Skeleton implementation only; not yet verified |

---

## File Structure & Architecture

### File Structure

```text
TauROS2/
├── README.md                     # Japanese README
├── README_EN.md                  # English README (this file)
├── AGENTS.md                     # Development guidelines & architecture notes
├── LICENSE                       # MIT License
├── Cargo.toml                    # Rust plugin (tauri-plugin-tauros2) manifest & features
├── build.rs                      # Build script generating Tauri permission schemas
├── package.json                  # TypeScript SDK (tauri-plugin-tauros2-api) manifest
├── rollup.config.js              # SDK bundler config (outputs ESM / CJS / .d.ts)
├── tsconfig.json                 # TypeScript build config
├── tsconfig.test.json            # TypeScript typecheck config for tests
├── vitest.config.ts              # Vitest unit test config
├── permissions/
│   ├── default.toml              # Default Tauri IPC permission set (tauros2:default)
│   ├── autogenerated/            # Auto-generated per-command permission files
│   └── schemas/                  # JSON schemas for permissions
├── src/                          # Rust Tauri v2 plugin implementation
│   ├── lib.rs                    # Plugin entrypoint (init()) & Tauros2Ext trait
│   ├── desktop.rs                # Desktop plugin state (Tauros2<R>)
│   ├── mobile.rs                 # Mobile plugin state (skeleton)
│   ├── commands.rs               # Tauri IPC commands invoked by the frontend
│   ├── config.rs                 # TransportConfig / QosProfile / TopicSpec / ConnectionState
│   ├── payload.rs                # WireFormat / RosPayload & binary IPC framing
│   ├── session.rs                # SessionManager / EntityRegistry (hot-swap & rate control)
│   ├── models.rs                 # IPC request/response models
│   ├── error.rs                  # Shared plugin Error / Result types
│   └── transport/
│       ├── mod.rs                # RosTransport abstraction traits & DefaultTransportFactory
│       ├── rmw_zenoh.rs          # rmw_zenoh_cpp compatible transport implementation
│       └── ros2dds_bridge.rs     # zenoh-bridge-ros2dds compatible transport implementation
├── guest-js/                     # Frontend TypeScript SDK
│   ├── index.ts                  # Public package entrypoint
│   ├── client.ts                 # Tauros2Client & binary IPC framing
│   ├── schema/
│   │   ├── types.ts              # Schema IR & TypeScript inference helpers (Infer, etc.)
│   │   └── primitives.ts         # defineMsg() & ros.* field builders
│   ├── codec/
│   │   ├── cdr.ts                # XCDR1 binary encoder / decoder (@foxglove/cdr)
│   │   └── json.ts               # JSON encoder / decoder (for rosbridge)
│   └── std/
│       └── index.ts              # Bundled standard message definitions
└── examples/
    ├── tauri-app-react/          # React + TypeScript Pub/Sub example Tauri app
    └── tauri-app-svelte/         # Svelte Pub/Sub example Tauri app
```

### Architecture & How It Works

TauROS2 splits responsibilities cleanly: **message schemas and serialization live in the frontend (TypeScript)**, while **session lifecycle, transport communication, and backpressure control live in the backend (Rust)**.

```mermaid
flowchart LR
    subgraph Frontend["Frontend (TypeScript / guest-js)"]
        DSL["Schema DSL & Standard Msgs (defineMsg / ros.*)"]
        Codec["XCDR1 / JSON Codec (@foxglove/cdr)"]
        Client["Tauros2Client (client.ts)"]
        DSL --> Codec --> Client
    end

    subgraph IPC["Tauri v2 Binary IPC"]
        PubIPC["publish_bytes (InvokeBody::Raw)"]
        SubIPC["create_subscriber (Tauri Channel)"]
    end

    subgraph Backend["Rust Plugin (src/)"]
        Cmd["commands.rs"]
        SM["SessionManager & EntityRegistry (session.rs)"]
        Rate["Rate-Control Worker (throttle_ms / latest_only)"]
        Trait["RosTransport Trait (transport/mod.rs)"]
        Cmd --> SM --> Trait
        SM <--> Rate
    end

    subgraph Transports["Transport Backends"]
        Rmw["rmw_zenoh.rs (KeyExpr / @ros2_lv / Attachment)"]
        Bridge["ros2dds_bridge.rs (scope/topic)"]
        Ws["rosbridge_ws (Planned)"]
        Trait --> Rmw
        Trait --> Bridge
        Trait -.-> Ws
    end

    subgraph ROS2["ROS 2 Network"]
        Nodes["rmw_zenohd / zenoh-bridge-ros2dds / ROS 2 Nodes"]
    end

    Client --> PubIPC --> Cmd
    Cmd --> SubIPC --> Client
    Rmw --> Nodes
    Bridge --> Nodes
```

#### 1. Schema DSL & Codecs (`guest-js/schema/`, `guest-js/codec/`)

- `defineMsg()` and `ros.*` (primitives, nested structs, unbounded/bounded/fixed arrays, bounded strings) generate both a runtime intermediate representation (IR) and compile-time TypeScript types (`Infer<typeof Schema>`).
- Based on the active transport's `WireFormat`, messages are serialized/deserialized as XCDR1 (little-endian with 4-byte encapsulation header via `@foxglove/cdr`) or JSON.

#### 2. Binary IPC Framing (`guest-js/client.ts`, `src/commands.rs`, `src/payload.rs`)

- To avoid JSON serialization and Base64 overhead on large or high-rate messages, payload transfers use Tauri v2 raw binary IPC:
  - **Publish (TS -> Rust)**: Sent to `publish_bytes` via `InvokeBody::Raw` as `[0..8]: publisher_id (u64 LE) | [8]: format_tag (u8) | [9..]: payload`.
  - **Subscribe (Rust -> TS)**: Streamed over `Channel<Response>` as `[0]: format_tag (u8) | [1..]: payload`.

#### 3. Zero-Downtime Hot-Swap & Rate Control in `SessionManager` (`src/session.rs`)

- Declared publisher/subscriber specs (`TopicSpec`) and delivery callbacks (`MessageSink`) are stored in `EntityRegistry`.
- When `connect()` reconnects or switches transports, `SessionManager` opens the new transport and re-attaches all registered entities **before** closing the previous transport, so the frontend does not need to recreate handles.
- Subscriptions configured with `throttle_ms` or `latest_only` are wrapped in a `tokio::sync::watch` channel and worker task in Rust, coalescing bursts to the latest sample so the WebView UI thread is not overwhelmed.

#### 4. Transport Abstraction & Protocol Compatibility (`src/transport/`)

- All backends implement `RosTransport` / `RawPublisher` / `RawSubscriber`, instantiated by `DefaultTransportFactory` from `TransportConfig`.
- **`rmw_zenoh.rs`**: Constructs data key expressions (`<domain_id>/<topic>/<dds_type>/<type_hash>`), node/entity liveliness tokens (`@ros2_lv/...`), and 33-byte publication attachments (sequence number, UNIX nanosecond timestamp, 16-byte GID) to interoperate directly with `rmw_zenoh_cpp`.
- **`ros2dds_bridge.rs`**: Publishes and subscribes XCDR1 payloads under `[<scope>/]<topic>` key expressions to interoperate with DDS-based ROS 2 nodes via `zenoh-bridge-ros2dds`.

---

## License

[MIT](./LICENSE)
