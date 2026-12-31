use serde::{Deserialize, Serialize};

use crate::payload::WireFormat;

/// Zenoh session operating mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZenohMode {
    Client,
    #[default]
    Peer,
}

/// ROS 2 distribution protocol compatibility mode for `rmw_zenoh_cpp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RmwZenohDistro {
    /// ROS 2 Humble (`TypeHashNotSupported`).
    #[default]
    Humble,
    /// ROS 2 Iron / Jazzy and newer (REP-2016 `RIHS01_...` type hash).
    JazzyPlus,
}

/// Transport connection configuration selected by the application.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransportConfig {
    /// Direct `rmw_zenoh_cpp` compatible Zenoh transport.
    #[serde(rename_all = "camelCase")]
    RmwZenoh {
        #[serde(default)]
        endpoints: Vec<String>,
        #[serde(default)]
        mode: ZenohMode,
        #[serde(default)]
        domain_id: u8,
        #[serde(default = "default_namespace")]
        namespace: String,
        #[serde(default = "default_node_name")]
        node_name: String,
        #[serde(default)]
        distro: RmwZenohDistro,
    },
    /// Eclipse `zenoh-bridge-ros2dds` compatible Zenoh transport.
    #[serde(rename = "zenoh_bridge_ros2dds", rename_all = "camelCase")]
    ZenohBridgeRos2Dds {
        #[serde(default)]
        endpoints: Vec<String>,
        #[serde(default)]
        mode: ZenohMode,
        #[serde(default)]
        scope: Option<String>,
    },
    /// Rust-side WebSocket transport (`rosbridge_suite` v2, planned for Phase 5).
    #[serde(rename_all = "camelCase")]
    RosbridgeWs {
        url: String,
        #[serde(default = "default_reconnect_interval_ms")]
        reconnect_interval_ms: u64,
    },
}

fn default_namespace() -> String {
    "/".to_string()
}

fn default_node_name() -> String {
    "tauros2".to_string()
}

const fn default_reconnect_interval_ms() -> u64 {
    3000
}

/// ROS 2 QoS reliability policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QosReliability {
    SystemDefault,
    #[default]
    Reliable,
    BestEffort,
}

/// ROS 2 QoS durability policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QosDurability {
    SystemDefault,
    TransientLocal,
    #[default]
    Volatile,
}

/// ROS 2 QoS history policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QosHistory {
    SystemDefault,
    #[default]
    KeepLast,
    KeepAll,
}

/// ROS 2 QoS profile applied to publishers, subscribers, and services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosProfile {
    #[serde(default)]
    pub reliability: QosReliability,
    #[serde(default)]
    pub durability: QosDurability,
    #[serde(default)]
    pub history: QosHistory,
    #[serde(default = "default_qos_depth")]
    pub depth: u32,
}

const fn default_qos_depth() -> u32 {
    10
}

impl Default for QosProfile {
    fn default() -> Self {
        Self {
            reliability: QosReliability::Reliable,
            durability: QosDurability::Volatile,
            history: QosHistory::KeepLast,
            depth: default_qos_depth(),
        }
    }
}

/// Specification for a ROS 2 topic publisher or subscriber.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSpec {
    /// ROS 2 topic name (e.g., `"/chatter"` or `"chatter"`).
    pub topic_name: String,
    /// ROS 2 message type name (e.g., `"std_msgs/msg/String"`).
    pub ros_type: String,
    /// Optional DDS type name (e.g., `"std_msgs::msg::dds_::String_"`). Derived from `ros_type` if omitted.
    #[serde(default)]
    pub dds_type: Option<String>,
    /// Optional REP-2016 type hash (e.g., `"RIHS01_..."`).
    #[serde(default)]
    pub type_hash: Option<String>,
    /// QoS profile (defaults to ROS 2 standard Reliable / Volatile / KeepLast(10)).
    #[serde(default)]
    pub qos: QosProfile,
}

impl TopicSpec {
    /// Returns the normalized absolute ROS 2 topic name starting with `/` and without trailing `/`.
    pub fn normalized_topic_name(&self) -> String {
        normalize_ros_name(&self.topic_name)
    }

    /// Returns the topic name stripped of leading and trailing `/` for Zenoh key expressions.
    pub fn stripped_topic_name(&self) -> String {
        self.normalized_topic_name().trim_matches('/').to_string()
    }

    /// Returns the DDS type string, deriving it from `ros_type` when `dds_type` is not provided.
    pub fn resolved_dds_type(&self) -> String {
        match &self.dds_type {
            Some(explicit) if !explicit.is_empty() => explicit.clone(),
            _ => ros_type_to_dds_type(&self.ros_type),
        }
    }
}

/// Specification for a ROS 2 service client or server (Phase 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSpec {
    pub service_name: String,
    pub ros_type: String,
    #[serde(default)]
    pub dds_type: Option<String>,
    #[serde(default)]
    pub type_hash: Option<String>,
    #[serde(default)]
    pub qos: QosProfile,
}

/// Delivery rate-control options for topic subscriptions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeOptions {
    /// Minimum interval in milliseconds between delivered messages (latest value wins within window).
    #[serde(default)]
    pub throttle_ms: Option<u64>,
    /// If true, coalesce unread backlog and keep only the latest received payload.
    #[serde(default)]
    pub latest_only: bool,
}

/// Current lifecycle state of the managed ROS 2 transport session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    #[serde(rename_all = "camelCase")]
    Connected {
        wire_format: WireFormat,
        session_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Error {
        message: String,
    },
}

/// Normalize a ROS 2 topic/namespace name to start with `/` and have no trailing `/` (except root `"/"`).
pub fn normalize_ros_name(name: &str) -> String {
    let trimmed = name.trim().trim_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// Convert a ROS 2 message or service type (e.g. `"sensor_msgs/msg/Joy"`) into a DDS type
/// (e.g. `"sensor_msgs::msg::dds_::Joy_"`).
pub fn ros_type_to_dds_type(ros_type: &str) -> String {
    if ros_type.contains("::dds_::") {
        return ros_type.to_string();
    }
    let mut parts: Vec<&str> = ros_type.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() >= 2 {
        let type_name = parts.pop().unwrap();
        let prefix = parts.join("::");
        format!("{prefix}::dds_::{type_name}_")
    } else {
        let mut result = ros_type.replace('/', "::");
        if !result.ends_with('_') {
            result.push('_');
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ros_names() {
        assert_eq!(normalize_ros_name(""), "/");
        assert_eq!(normalize_ros_name("/"), "/");
        assert_eq!(normalize_ros_name("chatter"), "/chatter");
        assert_eq!(normalize_ros_name("/chatter/"), "/chatter");
        assert_eq!(normalize_ros_name("/r1/joy"), "/r1/joy");
        assert_eq!(normalize_ros_name("r1/joy/"), "/r1/joy");
    }

    #[test]
    fn derives_dds_type_from_ros_type() {
        assert_eq!(
            ros_type_to_dds_type("std_msgs/msg/String"),
            "std_msgs::msg::dds_::String_"
        );
        assert_eq!(
            ros_type_to_dds_type("sensor_msgs/msg/Joy"),
            "sensor_msgs::msg::dds_::Joy_"
        );
        assert_eq!(
            ros_type_to_dds_type("robohan_msgs/msg/UpdateKfsPosition"),
            "robohan_msgs::msg::dds_::UpdateKfsPosition_"
        );
        assert_eq!(
            ros_type_to_dds_type("std_msgs::msg::dds_::String_"),
            "std_msgs::msg::dds_::String_"
        );
    }

    #[test]
    fn serializes_and_deserializes_transport_config_kinds() {
        let rmw_json = r#"{"kind":"rmw_zenoh","mode":"client","endpoints":["tcp/127.0.0.1:7447"],"domainId":0,"namespace":"/","nodeName":"tauros2_example","distro":"jazzy_plus"}"#;
        let rmw: TransportConfig = serde_json::from_str(rmw_json).unwrap();
        assert!(matches!(
            rmw,
            TransportConfig::RmwZenoh {
                mode: ZenohMode::Client,
                distro: RmwZenohDistro::JazzyPlus,
                ..
            }
        ));

        let bridge_json = r#"{"kind":"zenoh_bridge_ros2dds","mode":"client","endpoints":["tcp/127.0.0.1:7447"],"scope":null}"#;
        let bridge: TransportConfig = serde_json::from_str(bridge_json).unwrap();
        assert!(matches!(
            bridge,
            TransportConfig::ZenohBridgeRos2Dds {
                mode: ZenohMode::Client,
                scope: None,
                ..
            }
        ));
        assert_eq!(
            serde_json::to_value(&bridge).unwrap()["kind"],
            "zenoh_bridge_ros2dds"
        );

        let ws_json = r#"{"kind":"rosbridge_ws","url":"ws://127.0.0.1:9090"}"#;
        let ws: TransportConfig = serde_json::from_str(ws_json).unwrap();
        assert!(matches!(ws, TransportConfig::RosbridgeWs { .. }));
    }
}
