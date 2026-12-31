# TauROS2

**日本語** | [English](./README_EN.md)

> English documentation is available in [README_EN.md](./README_EN.md).

Tauri v2 を活用して、マルチプラットフォームで動作する ROS 2 向け GUI アプリケーションを構築するためのライブラリ（Rust プラグイン + TypeScript フロントエンド SDK）です。

> [!WARNING]
> **開発版に関する注意**
>
> TauROS2 は現在 **開発版（v0.1.0 / 未完成）** です。現時点で実装されているのは Phase 1 の Pub/Sub MVP を中心とした一部機能のみであり、Service・Action・Parameter・TF2・`RIHS01` 型ハッシュ自動算出・WebSocket トランスポートなどは未実装です。今後の開発で API や内部仕様に破壊的変更が入る可能性があります。本番用途での利用にはまだ適していません。

---

## 本プロジェクトの目的

TauROS2 は、Tauri v2 をベースに **軽量かつマルチプラットフォームな ROS 2 GUI を効率よく開発できる基盤** を提供することを目指しています。

- **フロントエンド（TypeScript）だけで ROS 2 通信を完結**:
  Zod ライクな Schema DSL（`defineMsg()` / `ros.*`）を用いて、標準メッセージだけでなくカスタムメッセージも TypeScript 側だけで定義できます。静的型推論と XCDR1 / JSON コーデックにより、メッセージ定義のたびにコード生成や Rust 側の再ビルドを行う手間を削減します。
- **設定によるトランスポートの切り替え**:
  `rmw_zenoh_cpp` 互換、`zenoh-bridge-ros2dds` 互換、将来的な Rust 側 WebSocket（`rosbridge_suite`）トランスポートを統一インターフェースで扱い、接続設定の変更だけで切り替えられます。
- **必要に応じた Rust 側からの直接拡張**:
  高頻度・低遅延処理やネイティブ連携が必要な場合は、Tauri の `app.tauros2().session()` を通じてフロントエンドと同一のセッション・エンティティ管理基盤を Rust 側から直接利用・拡張できます。

---

## どうやったら作れるか（セットアップ・利用手順）

現在 TauROS2 は crates.io および npm へ **まだリリースされていません**。そのため、現状は本リポジトリを `git clone` し、ローカルパス参照で利用する形になります。

### 前提環境

- **Rust**: `1.92` 以上（Rust Edition 2024）
- **Node.js / pnpm**: `pnpm` が利用可能な環境
- **Tauri v2 ビルド要件**: OS ごとのシステム依存パッケージ（[Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/) を参照）

### 1. リポジトリをクローンして SDK をビルドする

```bash
git clone https://github.com/LegitYew0108/TauROS2.git
cd TauROS2

# TypeScript フロントエンド SDK (dist-js/) をビルド
pnpm install
pnpm build
```

### 2. 自分の Tauri v2 アプリに組み込む

既存の Tauri v2 プロジェクト（または `pnpm create tauri-app` で作成したプロジェクト）から、クローンした `TauROS2` ディレクトリを参照します。

#### (1) Rust 側プラグインの追加 (`src-tauri/Cargo.toml`)

```toml
[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-tauros2 = { path = "/path/to/TauROS2" }
```

#### (2) プラグインの登録 (`src-tauri/src/lib.rs`)

```rust
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_tauros2::init())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

#### (3) パーミッションの許可 (`src-tauri/capabilities/default.json`)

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

#### (4) フロントエンド SDK の追加 (`package.json`)

```json
{
  "dependencies": {
    "@tauri-apps/api": "^2.0.0",
    "tauri-plugin-tauros2-api": "file:/path/to/TauROS2"
  }
}
```

追加後、アプリのディレクトリで依存パッケージをインストールします。

```bash
pnpm install
```

#### (5) フロントエンド（TypeScript）での利用例

```ts
import { createClient, defineMsg, Header, ros, stdMsgs } from 'tauri-plugin-tauros2-api'

const client = createClient()

// トランスポートへ接続（peer モードは外部ルータなしでローカルループバック可能）
await client.connect({
  kind: 'rmw_zenoh',
  distro: 'humble',
  domainId: 0,
  mode: 'peer', // 実 ROS 2 接続時は 'client' と endpoints: ['tcp/127.0.0.1:7447'] を指定
})

// 標準メッセージの Subscribe（間引きオプション付き）
const sub = await client.createSubscriber(
  '/chatter',
  stdMsgs.String,
  (msg) => {
    console.log('received:', msg.data)
  },
  { throttleMs: 100, latestOnly: true },
)

// 標準メッセージの Publish
const pub = await client.createPublisher('/chatter', stdMsgs.String)
await pub.publish({ data: 'Hello from TauROS2!' })

// カスタムメッセージの定義（Schema DSL）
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

// 終了時のクリーンアップ
await pub.destroy()
await telemetryPub.destroy()
await sub.destroy()
await client.disconnect()
```

### 3. 同梱サンプルアプリで動作確認する

リポジトリには **React 版**（[`examples/tauri-app-react`](./examples/tauri-app-react/README.md)）と **Svelte 版**（[`examples/tauri-app-svelte`](./examples/tauri-app-svelte/README.md)）のサンプルアプリが同梱されています。

```bash
# 1. リポジトリルートで SDK をビルド
pnpm install
pnpm build

# 2. サンプルアプリを起動（React 版の例。Svelte 版は examples/tauri-app-svelte）
cd examples/tauri-app-react
pnpm install
pnpm tauri dev
```

- **単体ループバック確認（ROS 2 不要）**: Transport に `rmw_zenoh_cpp` または `zenoh-bridge-ros2dds`、Zenoh Mode に `peer`（Endpoints 空欄）を選んで Connect し、同一トピックを Subscribe / Publish します。
- **実 ROS 2 との接続**: ROS 2 側で `ros2 run rmw_zenoh_cpp rmw_zenohd` または `zenoh-bridge-ros2dds` を起動し、アプリ側で Mode を `client`、Endpoints に `tcp/127.0.0.1:7447`（または対象ホスト IP）を指定して Connect します。

### 4. 開発・テストコマンド

```bash
# Rust 側のテスト & Lint
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings

# TypeScript SDK の型チェック・単体テスト・ビルド
pnpm typecheck
pnpm test
pnpm build
```

---

## 現状実装

現在の ROS 2 機能およびトランスポート・基盤機能の対応状況です（✅: 実装済み / ❌: 未実装）。

### ROS 2 機能対応状況

| 機能カテゴリ | 機能詳細 | 対応状況 | 備考 |
| --- | --- | :---: | --- |
| Topic | Publish / Subscribe | ✅ | XCDR1 バイナリ通信・型付き TS API 実装済み |
| Topic | QoS プロファイル指定 (`Reliability` / `Durability` / `History` / `Depth`) | ✅ | `rmw_zenoh_cpp` の Liveliness QoS 表現に対応 |
| Topic | 購読レート制御 (`throttleMs` / `latestOnly`) | ✅ | Rust 側 `SessionManager` による間引き・最新値優先配信 |
| Service | Service Client / Service Server | ❌ | 型・トレイト定義のみ用意（Phase 3 予定） |
| Action | Action Client / Action Server | ❌ | 未実装 |
| Parameter | パラメータ取得 / 設定 / 変更監視 | ❌ | 未実装 |
| TF2 | 座標変換ツリーの購読・参照 | ❌ | 未実装 |
| Graph / Discovery | トピック一覧・ノード一覧の取得 API | ❌ | `rmw_zenoh_cpp` の Liveliness トークン宣言のみ対応 |
| メッセージ定義 | TypeScript Schema DSL（カスタム型・ネスト・配列・境界付き型） | ✅ | `defineMsg()` / `ros.*` 実装済み |
| メッセージ定義 | 標準メッセージ型の同梱 | ✅ | `builtin_interfaces`, `std_msgs`, `geometry_msgs`, `sensor_msgs/Joy` の一部を同梱 |
| メッセージ定義 | REP-2016 `RIHS01` 型ハッシュの自動算出 | ❌ | 現状は `humble` の `TypeHashNotSupported` または `typeHash` 手動指定に対応 |

### トランスポート・基盤機能対応状況

| 項目 | 対応状況 | 備考 |
| --- | :---: | --- |
| `rmw_zenoh_cpp` 互換（ROS 2 Humble） | ✅ | データ KeyExpr、`@ros2_lv` Liveliness トークン、33 バイト Attachment 対応 |
| `rmw_zenoh_cpp` 互換（ROS 2 Iron / Jazzy 以降） | ✅ | `distro: 'jazzy_plus'` で動作（※ `typeHash` の手動指定が必要） |
| `zenoh-bridge-ros2dds` 互換 | ✅ | 任意 `scope` プレフィックス対応 |
| WebSocket（`rosbridge_suite` v2） | ❌ | JSON コーデック・設定型のみ実装済み（トランスポート本体は未実装） |
| トランスポート無停止切替・エンティティ自動再アタッチ | ✅ | 再接続・切替時に全 Pub/Sub を自動再登録 |
| バイナリ IPC（`InvokeBody::Raw` / `Channel<Response>`） | ✅ | JSON / Base64 変換を介さずバイナリ送受信 |
| Rust 側からの直接セッション拡張 (`app.tauros2().session()`) | ✅ | フロントエンドと同一の `SessionManager` を共有可能 |
| モバイルプラットフォーム（Android / iOS） | ❌ | スケルトン実装のみ・未検証 |

---

## ファイル構成と仕組み

### ファイル構成

```text
TauROS2/
├── README.md                     # 日本語版 README（本ファイル）
├── README_EN.md                  # 英語版 README
├── AGENTS.md                     # 開発ガイドライン・構成メモ
├── LICENSE                       # MIT ライセンス
├── Cargo.toml                    # Rust プラグイン (tauri-plugin-tauros2) 定義・Feature 設定
├── build.rs                      # Tauri パーミッションスキーマ自動生成スクリプト
├── package.json                  # TypeScript SDK (tauri-plugin-tauros2-api) 定義
├── rollup.config.js              # SDK バンドル設定 (ESM / CJS / .d.ts 出力)
├── tsconfig.json                 # TypeScript ビルド設定
├── tsconfig.test.json            # テスト用 TypeScript 型チェック設定
├── vitest.config.ts              # Vitest 単体テスト設定
├── permissions/
│   ├── default.toml              # 既定の Tauri IPC パーミッションセット (tauros2:default)
│   ├── autogenerated/            # ビルド時に自動生成されるコマンド別パーミッション
│   └── schemas/                  # パーミッション用 JSON スキーマ
├── src/                          # Rust 側 Tauri v2 プラグイン実装
│   ├── lib.rs                    # プラグイン初期化 (init())・Tauros2Ext トレイト
│   ├── desktop.rs                # デスクトップ向けプラグイン状態 (Tauros2<R>)
│   ├── mobile.rs                 # モバイル向けプラグイン状態（スケルトン）
│   ├── commands.rs               # フロントエンドから呼ばれる Tauri IPC コマンド
│   ├── config.rs                 # TransportConfig / QosProfile / TopicSpec / ConnectionState
│   ├── payload.rs                # WireFormat / RosPayload とバイナリ IPC フレーミング
│   ├── session.rs                # SessionManager / EntityRegistry（無停止切替・レート制御）
│   ├── models.rs                 # IPC リクエスト・レスポンス型
│   ├── error.rs                  # プラグイン共通 Error / Result 型
│   └── transport/
│       ├── mod.rs                # RosTransport 抽象トレイト・DefaultTransportFactory
│       ├── rmw_zenoh.rs          # rmw_zenoh_cpp 互換トランスポート実装
│       └── ros2dds_bridge.rs     # zenoh-bridge-ros2dds 互換トランスポート実装
├── guest-js/                     # フロントエンド TypeScript SDK
│   ├── index.ts                  # パッケージ公開エントリポイント
│   ├── client.ts                 # Tauros2Client・バイナリ IPC フレーム送受信
│   ├── schema/
│   │   ├── types.ts              # Schema IR・型推論ユーティリティ型 (Infer 等)
│   │   └── primitives.ts         # defineMsg() / ros.* ビルダー定義
│   ├── codec/
│   │   ├── cdr.ts                # XCDR1 バイナリエンコーダ / デコーダ (@foxglove/cdr)
│   │   └── json.ts               # JSON エンコーダ / デコーダ (rosbridge 用)
│   └── std/
│       └── index.ts              # 同梱標準メッセージ定義
└── examples/
    ├── tauri-app-react/          # React + TypeScript の Pub/Sub サンプル Tauri アプリ
    └── tauri-app-svelte/         # Svelte の Pub/Sub サンプル Tauri アプリ
```

### 仕組み（アーキテクチャ）

TauROS2 は「**型定義・シリアライズはフロントエンド（TypeScript）**」「**セッション管理・トランスポート通信・レート制御はバックエンド（Rust）**」という役割分担で動作します。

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

#### 1. Schema DSL とコーデック（`guest-js/schema/`, `guest-js/codec/`）

- `defineMsg()` と `ros.*`（プリミティブ・ネスト・可変長/境界付き/固定長配列・境界付き文字列）から内部 IR（中間表現）と TypeScript の静的型（`Infer<typeof Schema>`）を同時に生成します。
- 接続中トランスポートの `WireFormat` に応じて、XCDR1（`@foxglove/cdr` によるリトルエンディアン + 4 バイトカプセル化ヘッダ）または JSON へシリアライズ／デシリアライズします。

#### 2. バイナリ IPC フレーミング（`guest-js/client.ts`, `src/commands.rs`, `src/payload.rs`）

- 大容量・高頻度メッセージでの JSON シリアライズや Base64 変換のオーバーヘッドを避けるため、データ送受信には Tauri v2 の生バイナリ IPC を使用します。
  - **Publish（TS → Rust）**: `publish_bytes` コマンドへ `InvokeBody::Raw` として `[0..8]: publisher_id (u64 LE) | [8]: format_tag (u8) | [9..]: payload` を送信します。
  - **Subscribe（Rust → TS）**: `Channel<Response>` 経由で `[0]: format_tag (u8) | [1..]: payload` を配信します。

#### 3. `SessionManager` による無停止切替とレート制御（`src/session.rs`）

- 宣言された Publisher / Subscriber の仕様（`TopicSpec`）と配信先コールバック（`MessageSink`）は `EntityRegistry` に保持されます。
- `connect()` で再接続や別トランスポートへの切り替えを行う際、新しいトランスポートを開いて全エンティティを再アタッチしてから旧トランスポートを閉じるため、フロントエンド側でエンティティを作り直す必要がありません。
- `throttle_ms` や `latest_only` が指定された Subscriber は、Rust 側で `tokio::sync::watch` チャンネルとワーカータスクを挟んで最新メッセージへ間引き、WebView（UI スレッド）への過剰な負荷を防ぎます。

#### 4. トランスポート抽象とプロトコル互換（`src/transport/`）

- すべての通信バックエンドは `RosTransport` / `RawPublisher` / `RawSubscriber` トレイトを実装し、`DefaultTransportFactory` が `TransportConfig` に応じて生成します。
- **`rmw_zenoh.rs`**: データキー `<domain_id>/<topic>/<dds_type>/<type_hash>`、ノード／エンティティの Liveliness トークン（`@ros2_lv/...`）、および 33 バイトの Publication Attachment（シーケンス番号・UNIX ナノ秒タイムスタンプ・16 バイト GID）を生成し、`rmw_zenoh_cpp` ネットワークと直接通信します。
- **`ros2dds_bridge.rs`**: `[<scope>/]<topic>` 形式のキー式で XCDR1 ペイロードを送受信し、`zenoh-bridge-ros2dds` 経由で DDS ベースの ROS 2 ノードと通信します。

---

## ライセンス

[MIT](./LICENSE)
