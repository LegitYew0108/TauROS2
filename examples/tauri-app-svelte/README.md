# TauROS2 Pub/Sub Example (Svelte) (`examples/tauri-app-svelte`)

`tauri-plugin-tauros2` と `tauri-plugin-tauros2-api` を使って、フロントエンドのみ（TypeScript / JS）で ROS 2 トピックの **Publish / Subscribe** を試せるシンプルな Tauri v2 サンプルアプリです。

## 試せること

- **トランスポート切替**
  - `rmw_zenoh_cpp` 互換（ROS 2 Humble `TypeHashNotSupported` + Liveliness + Attachment）
  - `zenoh-bridge-ros2dds` 互換（任意 `scope` プレフィックス対応）
  - 接続中に別設定で再接続すると、アクティブな Publisher / Subscriber を自動再アタッチ（無停止切替）
- **メッセージ型（同梱標準型 + カスタム Schema DSL）**
  - `std_msgs/msg/String` (`/chatter`)
  - `std_msgs/msg/Bool` (`/manual_mode`)
  - `sensor_msgs/msg/Joy` (`/r1/joy`)
  - `example_msgs/msg/Telemetry`（フロントエンドで `defineMsg()` 定義したカスタム型：`Header` ネスト + `float32[]` + `uint8[4]`）
- **購読のレート制御**
  - `throttleMs` / `latestOnly` による間引き配信

## 起動手順

リポジトリルートでフロントエンド SDK をビルドしてから、サンプルアプリを起動します。

```bash
# 1. リポジトリルートで SDK をビルド
pnpm install
pnpm build

# 2. サンプルアプリの依存を入れて Tauri アプリを起動
cd examples/tauri-app-svelte
pnpm install
pnpm tauri dev
```

## 動作確認シナリオ

### A. 単体ループバックテスト（ROS 2 / 外部ルータ不要）

1. **Transport**: `rmw_zenoh_cpp (Humble)` または `zenoh-bridge-ros2dds`
2. **Zenoh Mode**: `peer`、**Endpoints**: 空欄のまま **Connect** をクリック
3. **Subscriber** パネルで **Subscribe** をクリック
4. **Publisher** パネルで **Publish Once** または **Start 1 Hz Auto-Publish** をクリック
5. XCDR1 バイナリエンコード → Tauri バイナリ IPC → Zenoh → Tauri Channel → XCDR1 デコードを経由して受信ログに表示されます。

### B. 実 ROS 2（`rmw_zenoh_cpp` / `zenoh-bridge-ros2dds`）との結合

- **`rmw_zenoh_cpp`（Humble）**:
  - ROS 2 側で `ros2 run rmw_zenoh_cpp rmw_zenohd` と `ros2 topic echo /chatter std_msgs/msg/String`（または `demo_nodes_cpp talker`）を起動
  - アプリで **Transport** = `rmw_zenoh_cpp`、**Zenoh Mode** = `client`、**Endpoints** = `tcp/127.0.0.1:7447`（またはロボット IP）にして **Connect**
- **`zenoh-bridge-ros2dds`**:
  - ROS 2 側で `zenoh-bridge-ros2dds` を起動
  - アプリで **Transport** = `zenoh-bridge-ros2dds`、**Zenoh Mode** = `client`、**Endpoints** = `tcp/127.0.0.1:7447` にして **Connect**
