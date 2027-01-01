# TauROS2 Architecture & Internals

[日本語](./ARCHITECTURE.md) | **English** | [Back to README](../README_EN.md)

> 日本語版のアーキテクチャドキュメントは [ARCHITECTURE.md](./ARCHITECTURE.md) をご覧ください。

This document describes the design philosophy, data flow, and internal mechanisms of TauROS2 in detail.

---

## 1. Overall Architecture & Separation of Responsibilities

TauROS2 separates responsibilities cleanly between the frontend (TypeScript / WebView) and the backend (Rust / Tauri plugin):

- **Frontend (`guest-js/`)**: Handles message schema definitions, compile-time TypeScript type inference, XCDR1 / JSON serialization and deserialization, and binary IPC frame packing/unpacking.
- **Backend (`src/`)**: Handles transport connection lifecycle, publisher/subscriber entity registration, automatic re-attachment on reconnect or transport switch, subscription rate control (backpressure), and ROS 2 wire-protocol transport I/O.

This architecture means **adding custom messages requires no external code generation or Rust recompilation**, while **network I/O and high-frequency message coalescing run natively in Rust with minimal overhead**.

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

---

## 2. Schema DSL & Codecs (`guest-js/schema/`, `guest-js/codec/`)

### Schema IR & Static Type Inference (`schema/types.ts`, `schema/primitives.ts`)

`defineMsg(rosType, shape, options)` simultaneously constructs a **runtime intermediate representation (IR: `FieldIr`)** and **compile-time TypeScript types (`Infer<typeof Schema>`)** from a single definition.

- **Supported field types**:
  - Primitives: `bool`, `byte`, `char`, `int8`, `uint8`, `int16`, `uint16`, `int32`, `uint32`, `int64` (`bigint`), `uint64` (`bigint`), `float32`, `float64`, `string`, `boundedString(maxLength)`
  - Arrays / sequences: `array(el)` (unbounded), `boundedArray(el, maxLength)` (bounded), `fixedArray(el, length)` (fixed-length)
  - Nested structs: Any `MsgSchema` can be embedded directly as a field inside another `MsgSchema` via its self-referential `ir` property
- **Automatic DDS type derivation**:
  - `rosTypeToDdsType()` converts a ROS 2 interface name (e.g., `"sensor_msgs/msg/Joy"`) into a DDS type string (e.g., `"sensor_msgs::msg::dds_::Joy_"`). This can be overridden via `options.ddsType`.
- **REP-2016 Type ID constants**:
  - `FIELD_TYPE_ID` stores ROS 2 TypeDescription-compatible field type IDs, laying the groundwork for future automatic `RIHS01` type hash calculation.

### XCDR1 Codec (`codec/cdr.ts`)

Uses `@foxglove/cdr` to encode and decode standard ROS 2 (DDS / `rmw_zenoh_cpp` / `zenoh-bridge-ros2dds`) **XCDR1 little-endian** payloads:

- Prepends the 4-byte encapsulation header (`EncapsulationKind.CDR_LE`: `[0x00, 0x01, 0x00, 0x00]`).
- Follows the ROS 2 convention for empty messages (e.g., `std_msgs/msg/Empty`) by serializing a single dummy `uint8(0)` byte.
- Uses bulk TypedArray read/write paths for numeric primitive arrays (`uint8[]`, `float32[]`, `int32[]`, etc.) to minimize per-element loop overhead.
- Validates UTF-8 byte lengths for `boundedString` and element counts for `boundedArray` / `fixedArray` during encoding.

### JSON Codec (`codec/json.ts`)

A JSON encoder/decoder is already implemented in preparation for the WebSocket (`rosbridge_suite` v2) transport:

- Serializes `int64` / `uint64` (`bigint` in TypeScript) as numbers when within `Number.MIN_SAFE_INTEGER..MAX_SAFE_INTEGER` and as strings otherwise, restoring them to `bigint` on decode.
- Supports `rosbridge_suite`'s Base64 string encoding for `uint8[]` / `byte[]` fields on decode.

---

## 3. Binary IPC Framing (`guest-js/client.ts`, `src/commands.rs`, `src/payload.rs`)

Sending images, point clouds, or high-rate sensor messages across the WebView-Rust boundary via JSON arrays or Base64 adds substantial CPU and memory overhead. TauROS2 avoids this by transferring raw bytes over **Tauri v2 binary IPC**.

### WireFormat Tags

| Tag (`u8`) | `WireFormat` | Usage |
| :---: | --- | --- |
| `0` | `Cdr` | XCDR1 binary (`rmw_zenoh_cpp`, `zenoh-bridge-ros2dds`) |
| `1` | `Json` | UTF-8 JSON text (`rosbridge_ws`) |

### Publish Frame (TypeScript -> Rust: `plugin:tauros2|publish_bytes`)

Sent via `invoke('plugin:tauros2|publish_bytes', Uint8Array)` and received in Rust as `tauri::ipc::InvokeBody::Raw`:

| Byte Range | Type | Description |
| --- | --- | --- |
| `0..8` | `u64` (Little Endian) | `publisher_id` (`EntityId` issued by `create_publisher`) |
| `8` | `u8` | `format_tag` (`0`: CDR / `1`: JSON) |
| `9..` | `[u8]` | Encoded payload bytes |

### Subscribe Frame (Rust -> TypeScript: `Channel<tauri::ipc::Response>`)

Streamed over the Tauri `Channel` passed to `create_subscriber` via `Response::new(Vec<u8>)`, and received in TypeScript as an `ArrayBuffer`:

| Byte Range | Type | Description |
| --- | --- | --- |
| `0` | `u8` | `format_tag` (`0`: CDR / `1`: JSON) |
| `1..` | `[u8]` | Encoded payload bytes |

### Pub/Sub Communication Sequence

```mermaid
sequenceDiagram
    participant TS as Frontend (Tauros2Client)
    participant IPC as Tauri Binary IPC
    participant SM as Rust SessionManager
    participant TR as RosTransport (Zenoh)

    TS->>IPC: create_subscriber(TopicSpec, Options, Channel)
    IPC->>SM: Register in EntityRegistry & spawn Rate Worker if needed
    SM->>TR: declare_subscriber(key_expr)

    TS->>IPC: create_publisher(TopicSpec)
    IPC->>SM: Register in EntityRegistry & allocate EntityId
    SM->>TR: declare_publisher(key_expr)
    SM-->>TS: { id: publisher_id }

    Note over TS: schema.encodeCdr(msg) + 9-byte Header
    TS->>IPC: publish_bytes(Raw Uint8Array)
    IPC->>SM: decode_publish_frame()
    SM->>TR: RawPublisher::publish(RosPayload::Cdr)

    TR-->>SM: Incoming Zenoh Sample -> MessageSink
    Note over SM: Apply throttle_ms / latest_only
    SM-->>IPC: Channel.send([format_tag | payload])
    IPC-->>TS: ArrayBuffer -> decodeSubscribeFrame() -> schema.decodeCdr()
```

---

## 4. `SessionManager` & `EntityRegistry` (`src/session.rs`)

`SessionManager` is the central coordinator for session state shared across the entire Tauri application.

### Connection Lifecycle States (`ConnectionState`)

- `Disconnected`: No active transport (registered entity specs are preserved)
- `Connecting`: Opening transport and re-attaching registered entities
- `Connected { wire_format, session_id }`: Active connection established
- `Error { message }`: Connection attempt failed

State transitions are broadcast over a `tokio::sync::watch` channel (`subscribe_status()`).

### Transport Reconnect & Switching (Break-Before-Make)

When `SessionManager::connect(config)` is called, it acquires `lifecycle_lock` and performs the reconnect/switch in five break-before-make steps:

1. Detaches any active `active_transport` and attached publisher/subscriber handles from the registry, updates the state to `Connecting`, and cleanly closes the previous subscribers and transport (preserving entity specs in `EntityRegistry`).
2. Opens the new `RosTransport` session via `TransportFactory::connect(&config)`.
   - If opening fails, transitions to `ConnectionState::Error` and returns the error (with no dangling old session).
3. Snapshots all registered publisher/subscriber specs (`TopicSpec`) and delivery callbacks (`MessageSink`) from `EntityRegistry` without holding locks across `.await` points.
4. Re-attaches every registered publisher and subscriber on the new transport.
   - If any attachment fails, closes all newly created handles and the new transport, transitions to `ConnectionState::Error`, and returns the error.
5. Installs the newly attached entity handles and `active_transport`, then transitions to `Connected`.

As a result, **switching target robots or changing transports (`rmw_zenoh` <-> `zenoh_bridge_ros2dds`) does not require recreating publishers or subscribers on the frontend**. Entities can also be declared while disconnected and will automatically attach once `connect()` is called.

### Subscription Rate Control (`throttle_ms` / `latest_only`)

Forwarding high-frequency topics (e.g., >100 Hz IMU or robot state) directly to the WebView can saturate the UI thread.

- When `throttle_ms` or `latest_only` is enabled, `wrap_delivery_sink()` inserts a Rust-side `tokio::sync::watch::channel<Option<RosPayload>>` and an async worker task between the transport and the IPC delivery callback.
- Because `watch` channels always **retain only the most recent value**, bursts are automatically coalesced to the latest sample and forwarded at most once per `throttle_ms` interval.
- Calling `destroy_subscriber()` undeclares the transport subscription and calls `abort()` on the worker task for clean teardown.

---

## 5. Transport Abstraction & Protocol Implementations (`src/transport/`)

### Trait Abstraction & Testability (`transport/mod.rs`)

- Every transport backend implements `RosTransport`, `RawPublisher`, and `RawSubscriber` (along with future `RawServiceClient` / `RawServiceServer` traits).
- Transport creation is abstracted behind `TransportFactory` (`DefaultTransportFactory` in production). Unit tests inject mock factories via `SessionManager::with_factory()` to verify reconnect/switching and throttling without needing a live network.
- Disabling the default `zenoh` Cargo feature strips Zenoh dependencies, allowing lightweight builds when future transports (such as the `websocket` feature) are used standalone.

### `rmw_zenoh_cpp` Compatible Transport (`transport/rmw_zenoh.rs`)

To interoperate directly with ROS 2's official `rmw_zenoh_cpp`, the Rust backend implements the following protocol elements:

1. **Data KeyExpr**:
   ```text
   <domain_id>/<stripped_topic_name>/<dds_type>/<type_hash>
   ```
   - Example (Humble): `0/chatter/std_msgs::msg::dds_::String_/TypeHashNotSupported`
   - Example (Jazzy+): `0/chatter/std_msgs::msg::dds_::String_/RIHS01_df668c74...`
   - `distro: 'humble'` automatically uses `TypeHashNotSupported`, whereas `distro: 'jazzy_plus'` validates that `TopicSpec.type_hash` is provided.
2. **Liveliness Tokens (for ROS 2 Graph Discovery)**:
   - Declares a node token (`NN`) on connect and entity tokens (`MP` / `MS`) on publisher/subscriber creation under the `@ros2_lv` prefix, making TauROS2 visible to tools such as `ros2 node list` and `ros2 topic info`.
   - Mangles `/` into `%` in namespaces and topic names (with root `"/"` encoded as `"%"`).
   - Encodes `QosProfile` (`Reliability`, `Durability`, `History`, `Depth`) into `rmw_zenoh_cpp`'s compact colon-delimited QoS string (e.g., `::,10:,:,:,,`).
3. **33-Byte Publication Attachment**:
   - Attaches a 33-byte metadata block to every Zenoh `put`:
     - `[0..8]`: Sequence number (`i64` LE, monotonically incremented per publisher)
     - `[8..16]`: Source timestamp in nanoseconds since UNIX epoch (`i64` LE)
     - `[16]`: GID length (constant `16`)
     - `[17..33]`: 16-byte publisher GID (deterministically derived from the liveliness KeyExpr via FNV-1a 128-bit hash)

### `zenoh-bridge-ros2dds` Compatible Transport (`transport/ros2dds_bridge.rs`)

Provides interoperability with DDS-based ROS 2 systems bridged via `zenoh-bridge-ros2dds`:

- **Data KeyExpr**:
  - Without `scope`: `<stripped_topic>` (e.g., `chatter`, `r1/joy`)
  - With `scope` (e.g., `"/bot1"`): `<stripped_scope>/<stripped_topic>` (e.g., `bot1/cmd_vel`)
- Exchanges raw XCDR1 payloads directly without `rmw_zenoh_cpp` liveliness tokens or attachments.

---

## 6. Direct Rust-Side Extension (`src/lib.rs`, `src/desktop.rs`)

Through the `Tauros2Ext` trait registered at plugin initialization, Rust code inside your Tauri app can access the exact same `SessionManager` via `app.tauros2()`:

```rust
use std::sync::Arc;
use tauri_plugin_tauros2::{QosProfile, RosPayload, SubscribeOptions, Tauros2Ext, TopicSpec};

// Access the shared session from Tauri setup or custom Rust commands
let session = app.tauros2().session().clone();

let spec = TopicSpec {
    topic_name: "/high_rate_sensor".to_string(),
    ros_type: "std_msgs/msg/UInt8MultiArray".to_string(),
    dds_type: None,
    type_hash: None,
    qos: QosProfile::default(),
};

let _sub_id = session
    .create_subscriber(
        spec,
        SubscribeOptions::default(),
        Arc::new(|payload: RosPayload| {
            let bytes = payload.as_bytes();
            // Process high-frequency data directly in Rust without hitting the WebView
            println!("received {} bytes in Rust", bytes.len());
        }),
    )
    .await?;
```

Because Rust-created entities live in the same `EntityRegistry`, calling `client.connect(...)` from the frontend to reconnect or switch transports automatically re-attaches Rust-side publishers and subscribers as well.

---

## 7. Tauri v2 Permission Model (`permissions/`, `build.rs`)

Following Tauri v2's capability-based security model, `tauri_plugin::Builder` in `build.rs` auto-generates per-command permissions under `permissions/autogenerated/`.

[`permissions/default.toml`](../permissions/default.toml) exposes the `tauros2:default` permission set containing:

- `allow-ping`
- `allow-connect` / `allow-disconnect` / `allow-status`
- `allow-create-publisher` / `allow-publish-bytes` / `allow-destroy-publisher`
- `allow-create-subscriber` / `allow-destroy-subscriber`

Applications requiring least-privilege access can grant individual `tauros2:allow-*` permissions in `capabilities/*.json` instead of `tauros2:default`.
