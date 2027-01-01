<p align="center">
  <img src="./assets/logo.svg" width="180" alt="TauROS2 Logo" />
</p>

<h1 align="center">TauROS2</h1>

<p align="center">
  <a href="https://crates.io/crates/tauri-plugin-tauros2"><img src="https://img.shields.io/crates/v/tauri-plugin-tauros2.svg" alt="crates.io" /></a>
  <a href="https://www.npmjs.com/package/tauri-plugin-tauros2-api"><img src="https://img.shields.io/npm/v/tauri-plugin-tauros2-api.svg" alt="npm" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>日本語</strong> | <a href="./README_EN.md">English</a>
</p>

> English documentation is available in [README_EN.md](./README_EN.md).

TauROS2 は、Tauri v2 を活用して、マルチプラットフォームで動作する ROS 2 向け GUI アプリケーションを構築するためのライブラリ（Rust プラグイン + TypeScript フロントエンド SDK）です。

> [!WARNING]
> **開発版に関する注意**
>
> TauROS2 は現在 **開発版（v0.1.x / 未完成）** です。現時点で実装されているのは Phase 1 の Pub/Sub MVP を中心とした一部機能のみであり、Service・Action・Parameter・TF2・`RIHS01` 型ハッシュ自動算出・WebSocket トランスポートなどは未実装です。今後の開発で API や内部仕様に破壊的変更が入る可能性があります。本番用途での利用にはまだ適していません。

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

## 使い方（セットアップ・使用手順）

TauROS2 は **crates.io**（Rust プラグイン: [`tauri-plugin-tauros2`](https://crates.io/crates/tauri-plugin-tauros2)）と **npm**（TypeScript SDK: [`tauri-plugin-tauros2-api`](https://www.npmjs.com/package/tauri-plugin-tauros2-api)）で公開されています。Tauri v2 アプリの Rust 側とフロントエンド側にそれぞれ導入して利用します（両パッケージのバージョンを揃えることを推奨します）。

### 前提環境

- **Rust**: `1.92` 以上（Rust Edition 2024）
- **Node.js / パッケージマネージャ**: `pnpm`（または `npm` / `yarn` 等）
- **Tauri v2 ビルド要件**: OS ごとのシステム依存パッケージ（[Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/) を参照）

### 1. 自分の Tauri v2 アプリに組み込む

既存の Tauri v2 プロジェクト（または `pnpm create tauri-app` で作成したプロジェクト）に TauROS2 を追加します。

#### (1) Rust 側プラグインの追加 (`src-tauri`)

```bash
cd src-tauri
cargo add tauri-plugin-tauros2
```

または `src-tauri/Cargo.toml` に直接追記します：

```toml
[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-tauros2 = "0.1"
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

#### (4) フロントエンド SDK の追加

アプリルートで TypeScript SDK をインストールします：

```bash
pnpm add tauri-plugin-tauros2-api
# npm を利用する場合:
# npm install tauri-plugin-tauros2-api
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

### 2. 同梱サンプルアプリで動作確認する

リポジトリには **React 版**（[`examples/tauri-app-react`](./examples/tauri-app-react/README.md)）と **Svelte 版**（[`examples/tauri-app-svelte`](./examples/tauri-app-svelte/README.md)）のサンプルアプリが同梱されています。

```bash
# 1. リポジトリをクローンして SDK をビルド
git clone https://github.com/LegitYew0108/TauROS2.git
cd TauROS2
pnpm install
pnpm build

# 2. サンプルアプリを起動（React 版の例。Svelte 版は examples/tauri-app-svelte）
cd examples/tauri-app-react
pnpm install
pnpm tauri dev
```

- **単体ループバック確認（ROS 2 不要）**: Transport に `rmw_zenoh_cpp` または `zenoh-bridge-ros2dds`、Zenoh Mode に `peer`（Endpoints 空欄）を選んで Connect し、同一トピックを Subscribe / Publish します。
- **実 ROS 2 との接続**: ROS 2 側で `ros2 run rmw_zenoh_cpp rmw_zenohd` または `zenoh-bridge-ros2dds` を起動し、アプリ側で Mode を `client`、Endpoints に `tcp/127.0.0.1:7447`（または対象ホスト IP）を指定して Connect します。

### 3. 開発・テストコマンド（リポジトリ開発者向け）

```bash
# Rust 側のフォーマット・Lint・テスト
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features

# TypeScript SDK の Lint / Format・型チェック・単体テスト・ビルド
pnpm check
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
| トランスポート切替・エンティティ自動再アタッチ | ✅ | 再接続・切替時に全 Pub/Sub を自動再登録（break-before-make） |
| バイナリ IPC（`InvokeBody::Raw` / `Channel<Response>`） | ✅ | JSON / Base64 変換を介さずバイナリ送受信 |
| Rust 側からの直接セッション拡張 (`app.tauros2().session()`) | ✅ | フロントエンドと同一の `SessionManager` を共有可能 |
| モバイルプラットフォーム（Android / iOS） | ❌ | スケルトン実装のみ・未検証 |

---

## ファイル構成と仕組み

### ファイル構成

```text
TauROS2/
├── .github/workflows/            # GitHub Actions CI (TS / Rust) & Release CD
├── README.md                     # 日本語版 README（本ファイル）
├── README_EN.md                  # 英語版 README
├── assets/
│   └── logo.svg                  # TauROS2 プロジェクトロゴ
├── docs/
│   ├── ARCHITECTURE.md           # アーキテクチャ・内部の仕組み詳細（日本語）
│   └── ARCHITECTURE_EN.md        # アーキテクチャ・内部の仕組み詳細（英語）
├── AGENTS.md                     # 開発ガイドライン・構成メモ
├── LICENSE                       # MIT ライセンス
├── Cargo.toml                    # Rust プラグイン (tauri-plugin-tauros2) 定義・Feature 設定
├── build.rs                      # Tauri パーミッションスキーマ自動生成スクリプト
├── package.json                  # TypeScript SDK (tauri-plugin-tauros2-api) 定義
├── biome.json                    # Biome (JS/TS Lint & Format) 設定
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
│   ├── session.rs                # SessionManager / EntityRegistry（再接続切替・レート制御）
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

### 仕組み（アーキテクチャ概要）

TauROS2 は「**型定義・シリアライズはフロントエンド（TypeScript）**」「**セッション管理・トランスポート通信・レート制御はバックエンド（Rust）**」という役割分担で動作します。

- **Schema DSL & コーデック**: TypeScript だけで標準・カスタムメッセージを定義し、XCDR1 / JSON へ変換します。
- **バイナリ IPC**: Tauri v2 の生バイナリ IPC（`InvokeBody::Raw` / `Channel`）で JSON / Base64 変換を介さず転送します。
- **`SessionManager`**: `EntityRegistry` に全 Pub/Sub を保持し、再接続・トランスポート切替時の自動再アタッチや `throttle_ms` / `latest_only` による間引き配信を行います。
- **マルチトランスポート**: `RosTransport` トレイトにより `rmw_zenoh_cpp` 互換・`zenoh-bridge-ros2dds` 互換などを統一的に扱います。

> [!NOTE]
> データフロー図、バイナリ IPC フレーム仕様、`rmw_zenoh_cpp` Liveliness / Attachment 仕様、再接続・トランスポート切替手順、Rust 側拡張例などの詳しい解説は **[docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)** を参照してください。

---

## ライセンス

[MIT](./LICENSE)
