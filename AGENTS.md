# AGENTS.md

## プロジェクトの目的

**TauROS2** は、Tauri v2 を活用して **マルチプラットフォームで動作する ROS 2 向け GUI を実装できるライブラリ** を提供することを目的としています。

- フロントエンド（TypeScript）だけで、カスタムメッセージを含む任意の ROS 2 通信を実装できること（Zod ライクな Schema DSL による型推論・コーデック・`RIHS01` 型ハッシュ算出）。
- 通信トランスポート（`rmw_zenoh_cpp` 互換 / `zenoh-bridge-ros2dds` 互換 / 将来的な Rust 側 WebSocket 転送）を設定で切り替えられること。
- 低遅延・高頻度処理などが必要な場合は、Tauri の Rust 側からも同じセッション・抽象化を直接拡張できること。

---

## フォルダ構成

※ 現在はリポジトリ初期化直後のため、以下は設計時点の Tauri v2 プラグイン構成（予定含む）です。実装の進展に合わせて随時更新してください。

```text
TauROS2/
├── AGENTS.md
├── README.md
├── LICENSE
├── .gitignore
├── Cargo.toml
├── build.rs
├── permissions/
├── src/
│   ├── lib.rs
│   ├── config.rs
│   ├── payload.rs
│   ├── session.rs
│   ├── commands.rs
│   ├── typed.rs
│   └── transport/
│       ├── mod.rs
│       ├── rmw_zenoh.rs
│       ├── ros2dds_bridge.rs
│       └── rosbridge_ws.rs
├── guest-js/
│   ├── package.json
│   └── src/
│       ├── schema/
│       ├── rihs01.ts
│       ├── codec/
│       │   ├── cdr.ts
│       │   └── json.ts
│       ├── std/
│       ├── client.ts
│       └── react/
└── examples/
    └── tauri-app/
```

### 重要なファイル・フォルダの説明

- `Cargo.toml` / `build.rs` / `permissions/`
  - Tauri v2 プラグイン（Rust クレート）のパッケージ定義、ビルドスクリプト、およびフロントエンドから呼び出せる IPC コマンドの権限（Capability / Permission）定義。
- `src/lib.rs`
  - プラグインのエントリポイント（`Plugin::Builder` 登録）と、Rust 側から直接プラグイン機能を利用するための `AppHandleExt` 公開 API。
- `src/config.rs` / `src/payload.rs`
  - トランスポート切替設定（`TransportConfig`）、トピック／QoS 仕様（`TopicSpec`）、ワイヤ形式（`WireFormat::{Cdr, Json}`）と共通ペイロード型（`RosPayload`）。
- `src/session.rs`
  - セッション管理（`SessionManager`）と登録済みエンティティ管理（`EntityRegistry`）。設定・トランスポート切替時の無停止差し替えと自動再アタッチを担う。
- `src/commands.rs`
  - フロントエンド向け Tauri IPC コマンドと、`tauri::ipc::Channel` によるバイナリストリーミング・レート制御窓口。
- `src/typed.rs`
  - Tauri アプリの Rust 側コードから型安全（`serde`）に Pub/Sub/Service を扱うためのラッパー。
- `src/transport/`
  - 通信方式を抽象化する `RosTransport` トレイト（`mod.rs`）と各バックエンド実装：
    - `rmw_zenoh.rs`: `rmw_zenoh_cpp` 互換（ROS 2 Humble の `TypeHashNotSupported` および Iron/Jazzy 以降の `RIHS01` 対応）
    - `ros2dds_bridge.rs`: Eclipse `zenoh-bridge-ros2dds` 互換
    - `rosbridge_ws.rs`: Rust 側 WebSocket 転送（`rosbridge_suite` 向け将来拡張枠）
- `guest-js/`
  - フロントエンド向け npm パッケージ（TypeScript SDK）。
    - `src/schema/`: Zod ライクなメッセージ／サービス／アクション Schema DSL と型推論（`Infer<T>`）
    - `src/rihs01.ts`: REP-2016 `TypeDescription` 生成と `RIHS01` SHA-256 ハッシュ計算
    - `src/codec/`: `WireFormat` に応じたエンコーダ／デコーダ（`cdr.ts`: XCDR1、`json.ts`: rosbridge JSON）
    - `src/std/`: `std_msgs`, `geometry_msgs`, `sensor_msgs` 等の標準メッセージ定義
    - `src/client.ts`: フレームワーク非依存のコア通信クライアント
    - `src/react/`: React 向けの薄いオプショナル Hooks 層
- `examples/tauri-app/`
  - プラグインの疎通確認・結合テストに使うサンプル Tauri アプリ。

---

## Git のブランチ戦略

- 特に指定がなかった場合、基本的に `feature` ブランチ（例: `feat/...`）で開発を行う。
- 現在のブランチが `main` にいるときは、作業を始める前に必ずユーザーに確認を取る。
- `feature` ブランチはユーザーの指示があった際に作成する（独断で作成しない）。
- 小規模な変更でもこまめにコミットを行う（Conventional Commits 形式に従い、コミット後は push する）。
- `feature` ブランチの目的が達成できた際は Pull Request (PR) を作成する。
