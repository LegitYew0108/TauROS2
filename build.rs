const COMMANDS: &[&str] = &[
    "ping",
    "connect",
    "disconnect",
    "status",
    "create_publisher",
    "publish_bytes",
    "destroy_publisher",
    "create_subscriber",
    "destroy_subscriber",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .ios_path("ios")
        .build();
}
