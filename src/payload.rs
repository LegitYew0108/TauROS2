use serde::{Deserialize, Serialize};

/// Wire serialization format used by a [`crate::transport::RosTransport`] backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFormat {
    /// XCDR1 binary payload (`rmw_zenoh_cpp`, `zenoh-bridge-ros2dds`).
    Cdr,
    /// JSON text payload (`rosbridge_suite` WebSocket, Phase 5).
    Json,
}

impl WireFormat {
    /// Compact binary tag used in Tauri raw IPC frames (`publish_bytes` / subscriber `Channel`).
    pub const fn tag(self) -> u8 {
        match self {
            Self::Cdr => 0,
            Self::Json => 1,
        }
    }

    /// Decode a wire format tag from a binary IPC frame.
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Cdr),
            1 => Some(Self::Json),
            _ => None,
        }
    }
}

/// Encoded ROS 2 message payload carried between IPC / Rust APIs and transports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RosPayload {
    /// XCDR1 binary payload (including the 4-byte encapsulation header).
    Cdr(Vec<u8>),
    /// UTF-8 JSON payload.
    Json(String),
}

impl RosPayload {
    /// Returns the [`WireFormat`] corresponding to this payload variant.
    pub fn wire_format(&self) -> WireFormat {
        match self {
            Self::Cdr(_) => WireFormat::Cdr,
            Self::Json(_) => WireFormat::Json,
        }
    }

    /// Borrows the raw payload bytes.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Cdr(bytes) => bytes.as_slice(),
            Self::Json(text) => text.as_bytes(),
        }
    }

    /// Consumes the payload and returns its underlying bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::Cdr(bytes) => bytes,
            Self::Json(text) => text.into_bytes(),
        }
    }

    /// Encodes this payload into the IPC frame format `[format_tag: u8 | payload_bytes...]`.
    pub fn to_ipc_frame(&self) -> Vec<u8> {
        let bytes = self.as_bytes();
        let mut frame = Vec::with_capacity(1 + bytes.len());
        frame.push(self.wire_format().tag());
        frame.extend_from_slice(bytes);
        frame
    }

    /// Decodes a payload from `(format_tag, payload_bytes)`.
    pub fn from_tagged_bytes(tag: u8, bytes: Vec<u8>) -> Result<Self, &'static str> {
        match WireFormat::from_tag(tag) {
            Some(WireFormat::Cdr) => Ok(Self::Cdr(bytes)),
            Some(WireFormat::Json) => String::from_utf8(bytes)
                .map(Self::Json)
                .map_err(|_| "JSON payload is not valid UTF-8"),
            None => Err("unknown wire format tag"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_tag_roundtrip() {
        assert_eq!(
            WireFormat::from_tag(WireFormat::Cdr.tag()),
            Some(WireFormat::Cdr)
        );
        assert_eq!(
            WireFormat::from_tag(WireFormat::Json.tag()),
            Some(WireFormat::Json)
        );
        assert_eq!(WireFormat::from_tag(255), None);
    }

    #[test]
    fn ipc_frame_roundtrip_cdr_and_json() {
        let cdr = RosPayload::Cdr(vec![0x00, 0x01, 0x00, 0x00, 0x01]);
        let frame = cdr.to_ipc_frame();
        assert_eq!(frame[0], 0);
        let decoded = RosPayload::from_tagged_bytes(frame[0], frame[1..].to_vec()).unwrap();
        assert_eq!(decoded, cdr);

        let json = RosPayload::Json(r#"{"data":"hello"}"#.to_string());
        let frame = json.to_ipc_frame();
        assert_eq!(frame[0], 1);
        let decoded = RosPayload::from_tagged_bytes(frame[0], frame[1..].to_vec()).unwrap();
        assert_eq!(decoded, json);
    }
}
