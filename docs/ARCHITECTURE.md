# TauROS2 アーキテクチャと内部の仕組み

**日本語** | [English](./ARCHITECTURE_EN.md) | [README へ戻る](../README.md)

> English architecture documentation is available in [ARCHITECTURE_EN.md](./ARCHITECTURE_EN.md).

本ドキュメントでは、TauROS2 の設計思想・データフロー・内部モジュールの仕組みを詳しく解説します。

---

## 1. 全体アーキテクチャと責務分離

TauROS2 は、フロントエンド（TypeScript / WebView）とバックエンド（Rust / Tauri プラグイン）の責務を明確に分離しています。

- **フロントエンド (`guest-js/`)**: メッセージのスキーマ定義、TypeScript による静的型推論、XCDR1 / JSON のシリアライズ・デシリアライズ、バイナリ IPC フレームのパック／アンパックを担当します。
- **バックエンド (`src/`)**: トランスポート接続のライフサイクル管理、Publisher / Subscriber の登録管理、再接続・トランスポート切替時の自動再アタッチ、購読メッセージのレート制御（バックプレッシャ）、および ROS 2 互換プロトコルの送受信を担当します。

この分離により、**カスタムメッセージを追加しても Rust 側の再コンパイルやコード生成が不要** になる一方、**ネットワーク接続や高頻度データの間引き処理はネイティブ（Rust）側で低オーバーヘッドに実行** できます。

```mermaid
flowchart LR
    subgraph Frontend["フロントエンド (TypeScript / guest-js)"]
        DSL["Schema DSL & 標準型 (defineMsg / ros.*)"]
        Codec["XCDR1 / JSON Codec (@foxglove/cdr)"]
        Client["Tauros2Client (client.ts)"]
        DSL --> Codec --> Client
    end

    subgraph IPC["Tauri v2 バイナリ IPC"]
        PubIPC["publish_bytes (InvokeBody::Raw)"]
        SubIPC["create_subscriber (Tauri Channel)"]
    end

    subgraph Backend["Rust プラグイン (src/)"]
        Cmd["commands.rs"]
        SM["SessionManager & EntityRegistry (session.rs)"]
        Rate["レート制御ワーカー (throttle_ms / latest_only)"]
        Trait["RosTransport トレイト (transport/mod.rs)"]
        Cmd --> SM --> Trait
        SM <--> Rate
    end

    subgraph Transports["トランスポート実装"]
        Rmw["rmw_zenoh.rs (KeyExpr / @ros2_lv / Attachment)"]
        Bridge["ros2dds_bridge.rs (scope/topic)"]
        Ws["rosbridge_ws (未実装・予定)"]
        Trait --> Rmw
        Trait --> Bridge
        Trait -.-> Ws
    end

    subgraph ROS2["ROS 2 ネットワーク"]
        Nodes["rmw_zenohd / zenoh-bridge-ros2dds / ROS 2 Nodes"]
    end

    Client --> PubIPC --> Cmd
    Cmd --> SubIPC --> Client
    Rmw --> Nodes
    Bridge --> Nodes
```

---

## 2. Schema DSL とコーデック（`guest-js/schema/`, `guest-js/codec/`）

### Schema IR と静的型推論 (`schema/types.ts`, `schema/primitives.ts`)

`defineMsg(rosType, shape, options)` は、メッセージ構造から **実行時の中間表現（IR: `FieldIr`）** と **コンパイル時の TypeScript 型（`Infer<typeof Schema>`）** を同時に構築します。

- **対応フィールド型**:
  - プリミティブ: `bool`, `byte`, `char`, `int8`, `uint8`, `int16`, `uint16`, `int32`, `uint32`, `int64` (`bigint`), `uint64` (`bigint`), `float32`, `float64`, `string`, `boundedString(maxLength)`
  - 配列・シーケンス: `array(el)`（可変長）, `boundedArray(el, maxLength)`（上限付き可変長）, `fixedArray(el, length)`（固定長）
  - ネスト構造体: 任意の `MsgSchema` をそのまま別メッセージのフィールドとして埋め込み可能（自己参照 `ir` プロパティによる合成）
- **DDS 型名の自動導出**:
  - `rosType`（例: `"sensor_msgs/msg/Joy"`）から DDS 型名（例: `"sensor_msgs::msg::dds_::Joy_"`）を `rosTypeToDdsType()` で自動変換します。必要であれば `options.ddsType` で上書きできます。
- **REP-2016 Type ID 定数**:
  - `FIELD_TYPE_ID` に ROS 2 TypeDescription 互換のフィールド型 ID を保持しており、今後の `RIHS01` 型ハッシュ自動算出の基盤になっています。

### XCDR1 コーデック (`codec/cdr.ts`)

`@foxglove/cdr` を用いて、ROS 2（DDS / `rmw_zenoh_cpp` / `zenoh-bridge-ros2dds`）標準の **XCDR1 リトルエンディアン** 形式へエンコード／デコードします。

- 先頭に 4 バイトのカプセル化ヘッダ（`EncapsulationKind.CDR_LE`: `[0x00, 0x01, 0x00, 0x00]`）を付与します。
- ROS 2 仕様に従い、フィールドを持たない空メッセージ（例: `std_msgs/msg/Empty`）はダミーの 1 バイト（`uint8(0)`）としてシリアライズします。
- 数値プリミティブの配列（`uint8[]`, `float32[]`, `int32[]` 等）は TypedArray 向けの専用一括読み書きパスを使用し、要素ごとのループオーバーヘッドを抑えています。
- `boundedString` / `boundedArray` / `fixedArray` については、エンコード時に UTF-8 バイト長や要素数のバリデーションを行います。

### JSON コーデック (`codec/json.ts`)

将来的な WebSocket（`rosbridge_suite` v2）トランスポート向けに JSON シリアライズ／デシリアライズも実装済みです。

- `int64` / `uint64`（TypeScript 上は `bigint`）は安全な整数範囲内なら数値、範囲外なら文字列として JSON 化し、デコード時に `bigint` へ復元します。
- `rosbridge_suite` が `uint8[]` / `byte[]` を Base64 文字列で送信する仕様にも対応し、受信時に自動デコードします。

---

## 3. バイナリ IPC フレーミング（`guest-js/client.ts`, `src/commands.rs`, `src/payload.rs`）

画像・点群・高頻度センサーデータなどを WebView と Rust 間でやり取りする際、JSON 配列や Base64 変換を行うと CPU・メモリ負荷が急増します。TauROS2 では、データ本体を **Tauri v2 の生バイナリ IPC** で直接転送します。

### WireFormat タグ

| タグ値 (`u8`) | `WireFormat` | 用途 |
| :---: | --- | --- |
| `0` | `Cdr` | XCDR1 バイナリ（`rmw_zenoh_cpp`, `zenoh-bridge-ros2dds`） |
| `1` | `Json` | UTF-8 JSON テキスト（`rosbridge_ws` 用） |

### Publish フレーム（TypeScript → Rust: `plugin:tauros2|publish_bytes`）

`invoke('plugin:tauros2|publish_bytes', Uint8Array)` により `tauri::ipc::InvokeBody::Raw` として渡されます。

| バイト範囲 | 型 | 内容 |
| --- | --- | --- |
| `0..8` | `u64` (Little Endian) | `publisher_id`（`create_publisher` で払い出された `EntityId`） |
| `8` | `u8` | `format_tag`（`0`: CDR / `1`: JSON） |
| `9..` | `[u8]` | エンコード済みペイロード本体 |

### Subscribe フレーム（Rust → TypeScript: `Channel<tauri::ipc::Response>`）

`create_subscriber` 時に渡された Tauri `Channel` へ `Response::new(Vec<u8>)` で送信され、TypeScript 側では `ArrayBuffer` として受け取ります。

| バイト範囲 | 型 | 内容 |
| --- | --- | --- |
| `0` | `u8` | `format_tag`（`0`: CDR / `1`: JSON） |
| `1..` | `[u8]` | エンコード済みペイロード本体 |

### Pub/Sub 通信シーケンス

```mermaid
sequenceDiagram
    participant TS as Frontend (Tauros2Client)
    participant IPC as Tauri Binary IPC
    participant SM as Rust SessionManager
    participant TR as RosTransport (Zenoh)

    TS->>IPC: create_subscriber(TopicSpec, Options, Channel)
    IPC->>SM: EntityRegistry へ登録 & 必要に応じ Rate Worker 起動
    SM->>TR: declare_subscriber(key_expr)

    TS->>IPC: create_publisher(TopicSpec)
    IPC->>SM: EntityRegistry へ登録 & EntityId 発行
    SM->>TR: declare_publisher(key_expr)
    SM-->>TS: { id: publisher_id }

    Note over TS: schema.encodeCdr(msg) + 9-byte Header
    TS->>IPC: publish_bytes(Raw Uint8Array)
    IPC->>SM: decode_publish_frame()
    SM->>TR: RawPublisher::publish(RosPayload::Cdr)

    TR-->>SM: Incoming Zenoh Sample -> MessageSink
    Note over SM: throttle_ms / latest_only 適用
    SM-->>IPC: Channel.send([format_tag | payload])
    IPC-->>TS: ArrayBuffer -> decodeSubscribeFrame() -> schema.decodeCdr()
```

---

## 4. `SessionManager` と `EntityRegistry`（`src/session.rs`）

`SessionManager` は、アプリケーション全体で共有されるセッション状態管理の中心です。

### 接続ライフサイクル状態 (`ConnectionState`)

- `Disconnected`: 未接続（登録済みエンティティの仕様は保持）
- `Connecting`: トランスポート接続・エンティティ再アタッチ実行中
- `Connected { wire_format, session_id }`: 接続完了
- `Error { message }`: 接続失敗

状態変化は `tokio::sync::watch` チャネル（`subscribe_status()`）で監視できます。

### トランスポート再接続・切替（break-before-make）の仕組み

`SessionManager::connect(config)` が呼ばれると、`lifecycle_lock` で排他制御しつつ以下の順序（break-before-make）で再接続・切替を行います。

1. 既存の `active_transport` およびアタッチ済みの Publisher / Subscriber ハンドルをレジストリから切り離し、状態を `Connecting` へ更新した上で旧 Subscriber と旧トランスポートをクリーンにクローズする（エンティティ定義は `EntityRegistry` に保持）。
2. `TransportFactory::connect(&config)` で新しい `RosTransport` セッションを開く。
   - 失敗した場合は `ConnectionState::Error` へ遷移してエラーを返す（旧セッションは残存しない）。
3. `EntityRegistry` に保存されているすべての Publisher / Subscriber の仕様（`TopicSpec`）と配信先（`MessageSink`）をスナップショット取得する（`await` を跨いでロックを持たない設計）。
4. 新しいトランスポート上で全 Publisher / Subscriber を再アタッチする。
   - 途中で失敗した場合は、作成途中の新ハンドルと新トランスポートをすべて閉じ、`ConnectionState::Error` へ遷移してエラーを返す。
5. 全エンティティの再アタッチが完了したら、レジストリ内のハンドルと `active_transport` を設定し、`Connected` 状態へ遷移する。

これにより、**接続先ロボットの変更やトランスポート方式（`rmw_zenoh` ↔ `zenoh_bridge_ros2dds`）の切替を行っても、フロントエンド側で Publisher / Subscriber を作り直す必要がありません**。また、未接続状態で先に Publisher / Subscriber を作成しておき、後から `connect()` しても自動的にアタッチされます。

### 購読レート制御 (`throttle_ms` / `latest_only`)

高頻度トピック（例: 100 Hz 以上の IMU や制御状態）をそのまま WebView へ送り続けると、フロントエンドの描画が詰まる原因になります。

- `throttle_ms` または `latest_only` が有効な Subscriber に対して、`wrap_delivery_sink()` が Rust 側に `tokio::sync::watch::channel<Option<RosPayload>>` と非同期ワーカータスクを挟みます。
- `watch` チャネルは常に **最新の 1 件だけを上書き保持** する性質を持つため、バースト受信時は途中の古いサンプルを自動的に間引き、指定間隔（`throttle_ms`）ごとに最新値のみを IPC 経由でフロントエンドへ配信します。
- `destroy_subscriber()` が呼ばれると、トランスポート側の購読解除と同時にワーカータスクも `abort()` で確実に停止します。

---

## 5. トランスポート抽象とプロトコル実装（`src/transport/`）

### トレイト抽象とテスト容易性 (`transport/mod.rs`)

- すべてのトランスポートは `RosTransport`、`RawPublisher`、`RawSubscriber`（および将来用の `RawServiceClient` / `RawServiceServer`）トレイトを実装します。
- セッション生成は `TransportFactory` トレイト経由で行われ、通常は `DefaultTransportFactory` を使用します。テスト時は `SessionManager::with_factory()` にモックファクトリを注入することで、ネットワークなしで再接続切替や間引き動作を単体テストできます。
- Cargo feature `zenoh`（既定で有効）を無効化すると Zenoh 依存を外した構成も可能で、将来的な `websocket` feature のみの軽量ビルドにも対応できる構造になっています。

### `rmw_zenoh_cpp` 互換トランスポート (`transport/rmw_zenoh.rs`)

ROS 2 の公式 Zenoh RMW である `rmw_zenoh_cpp` と直接通信するため、以下のプロトコル要素を Rust 側で実装しています。

1. **データ KeyExpr**:
   ```text
   <domain_id>/<stripped_topic_name>/<dds_type>/<type_hash>
   ```
   - 例（Humble）: `0/chatter/std_msgs::msg::dds_::String_/TypeHashNotSupported`
   - 例（Jazzy+）: `0/chatter/std_msgs::msg::dds_::String_/RIHS01_df668c74...`
   - `distro: 'humble'` では自動的に `TypeHashNotSupported` を使用し、`distro: 'jazzy_plus'` では `TopicSpec.type_hash` の指定を必須として検証します。
2. **Liveliness トークン（ROS 2 Graph 認識用）**:
   - セッション接続時にノードトークン（`NN`）、Publisher / Subscriber 作成時にエンティティトークン（`MP` / `MS`）を `@ros2_lv` プレフィックス配下で宣言します。これにより、ROS 2 側の `ros2 node list` や `ros2 topic info` 等から TauROS2 ノードが認識されます。
   - 名前空間やトピック名の `/` は `%` にマングリングされます（ルート `"/"` は `"%"`）。
   - QoS（`Reliability`, `Durability`, `History`, `Depth`）も `rmw_zenoh_cpp` 仕様のコロン区切り文字列（例: `::,10:,:,:,,`）へエンコードして付与します。
3. **33 バイト Publication Attachment**:
   - Publish 時に Zenoh の attachment として以下の 33 バイトを付与します。
     - `[0..8]`: シーケンス番号（`i64` LE、Publisher ごとに単調増加）
     - `[8..16]`: ソースタイムスタンプ（UNIX エポックからのナノ秒、`i64` LE）
     - `[16]`: GID 長（固定値 `16`）
     - `[17..33]`: 16 バイトの Publisher GID（Liveliness KeyExpr から FNV-1a 128-bit ハッシュで決定的に導出）

### `zenoh-bridge-ros2dds` 互換トランスポート (`transport/ros2dds_bridge.rs`)

既存の DDS ベース ROS 2 環境と `zenoh-bridge-ros2dds` 経由で通信するためのバックエンドです。

- **データ KeyExpr**:
  - `scope` 未指定時: `<stripped_topic>`（例: `chatter`, `r1/joy`）
  - `scope` 指定時（例: `"/bot1"`）: `<stripped_scope>/<stripped_topic>`（例: `bot1/cmd_vel`）
- ペイロードは XCDR1 バイナリをそのまま送受信します（`rmw_zenoh_cpp` のような Liveliness / Attachment は不要）。

---

## 6. Rust 側からの直接拡張（`src/lib.rs`, `src/desktop.rs`）

プラグイン初期化時に登録される `Tauros2Ext` トレイトにより、Tauri アプリの Rust コードから `app.tauros2()` 経由で同一の `SessionManager` に直接アクセスできます。

```rust
use std::sync::Arc;
use tauri_plugin_tauros2::{QosProfile, RosPayload, SubscribeOptions, Tauros2Ext, TopicSpec};

// Tauri の setup や独自コマンド内から同一セッションを利用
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
            // WebView を経由せず Rust 側で直接低遅延処理を実行
            println!("received {} bytes in Rust", bytes.len());
        }),
    )
    .await?;
```

フロントエンドからの接続・トランスポート切替操作（`client.connect(...)`）が行われると、Rust 側から登録した Publisher / Subscriber も同じ `EntityRegistry` で管理されているため自動的に再アタッチされます。

---

## 7. Tauri v2 パーミッションモデル（`permissions/`, `build.rs`）

Tauri v2 の Capability ベースセキュリティモデルに従い、`build.rs` の `tauri_plugin::Builder` が全 IPC コマンドのパーミッション定義を `permissions/autogenerated/` へ自動生成します。

[`permissions/default.toml`](../permissions/default.toml) では既定セット `tauros2:default` として以下のコマンドを許可しています。

- `allow-ping`
- `allow-connect` / `allow-disconnect` / `allow-status`
- `allow-create-publisher` / `allow-publish-bytes` / `allow-destroy-publisher`
- `allow-create-subscriber` / `allow-destroy-subscriber`

アプリ側で最小権限を適用したい場合は、`tauros2:default` の代わりに個別の `tauros2:allow-*` パーミッションを `capabilities/*.json` に指定することも可能です。
