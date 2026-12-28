# AGENTS.md

## プロジェクトの目的

**TauROS2** は、Tauri v2 を活用して **マルチプラットフォームで動作する ROS 2 向け GUI を実装できるライブラリ** を提供することを目的としています。

- フロントエンド（TypeScript）だけで、カスタムメッセージを含む任意の ROS 2 通信を実装できること（Zod ライクな Schema DSL による型推論・コーデック・`RIHS01` 型ハッシュ算出）。
- 通信トランスポート（`rmw_zenoh_cpp` 互換 / `zenoh-bridge-ros2dds` 互換 / 将来的な Rust 側 WebSocket 転送）を設定で切り替えられること。
- 低遅延・高頻度処理などが必要な場合は、Tauri の Rust 側からも同じセッション・抽象化を直接拡張できること。

---

## フォルダ構成

```text
TauROS2/
├── AGENTS.md
├── README.md
├── LICENSE
├── .gitignore
├── Cargo.toml
├── build.rs
├── package.json
├── pnpm-lock.yaml
├── rollup.config.js
├── tsconfig.json
├── permissions/
│   └── default.toml
├── src/
│   ├── lib.rs
│   ├── desktop.rs
│   ├── mobile.rs
│   ├── commands.rs
│   ├── models.rs
│   └── error.rs
├── guest-js/
│   └── index.ts
└── examples/
    └── tauri-app/
        ├── package.json
        ├── vite.config.js
        ├── src/
        └── src-tauri/
```

### 重要なファイル・フォルダの説明

- `Cargo.toml` / `build.rs`
  - Tauri v2 プラグイン（クレート名: `tauri-plugin-tauros2`）のパッケージ定義およびビルドスクリプト（`tauri-plugin` によるパーミッションスキーマ自動生成）。
- `permissions/`
  - フロントエンドから呼び出せる Tauri IPC コマンドの権限（Permission / Capability）定義。`default.toml` に既定の許可セットを記述する。
- `src/lib.rs`
  - プラグインのエントリポイント（`init()` による `Plugin::Builder` 登録）と、Rust 側から `app.tauros2()` 経由でプラグイン機能へアクセスするための `Tauros2Ext` トレイト定義。
- `src/desktop.rs` / `src/mobile.rs`
  - プラットフォーム別のプラグイン状態管理・初期化処理（`Tauros2<R>` 構造体）。
- `src/commands.rs`
  - フロントエンド（`guest-js`）から `invoke` される Tauri IPC コマンド定義。
- `src/models.rs` / `src/error.rs`
  - IPC リクエスト／レスポンス用のデータ型定義とプラグイン共通の `Error` / `Result` 型。
- `guest-js/` / `package.json` / `rollup.config.js` / `tsconfig.json`
  - フロントエンド向け TypeScript SDK（パッケージ名: `tauri-plugin-tauros2-api`）。`guest-js/index.ts` がエントリポイントで、`pnpm build`（Rollup）により `dist-js/` へ ESM/CJS/型定義（`.d.ts`）を出力する。
- `examples/tauri-app/`
  - プラグインを組み込んで動作確認・結合検証を行うためのサンプル Tauri アプリ（Svelte + Vite + `src-tauri`）。

---

## Git のブランチ戦略

- 特に指定がなかった場合、基本的に `feature` ブランチ（例: `feat/...`）で開発を行う。
- 現在のブランチが `main` にいるときは、作業を始める前に必ずユーザーに確認を取る。
- `feature` ブランチはユーザーの指示があった際に作成する（独断で作成しない）。
- 小規模な変更でもこまめにコミットを行う（Conventional Commits 形式に従い、コミット後は push する）。
- `feature` ブランチの目的が達成できた際は Pull Request (PR) を作成する。
