use std::sync::Arc;

use tauri::{
    AppHandle, Runtime, command,
    ipc::{Channel, InvokeBody, Request, Response},
};

use crate::Tauros2Ext;
use crate::config::{ConnectionState, SubscribeOptions, TopicSpec, TransportConfig};
use crate::error::{Error, Result};
use crate::models::*;
use crate::payload::RosPayload;
use crate::session::EntityId;

/// Minimum byte length for a `publish_bytes` binary frame:
/// `[0..8]: publisher_id (u64 LE)` + `[8]: wire_format_tag (u8)` + `[9..]: payload bytes`.
const PUBLISH_FRAME_HEADER_LEN: usize = 9;

#[command]
pub(crate) async fn ping<R: Runtime>(
    app: AppHandle<R>,
    payload: PingRequest,
) -> Result<PingResponse> {
    app.tauros2().ping(payload)
}

#[command]
pub(crate) async fn connect<R: Runtime>(
    app: AppHandle<R>,
    config: TransportConfig,
) -> Result<ConnectResponse> {
    app.tauros2().connect(config).await
}

#[command]
pub(crate) async fn disconnect<R: Runtime>(app: AppHandle<R>) -> Result<()> {
    app.tauros2().disconnect().await
}

#[command]
pub(crate) async fn status<R: Runtime>(app: AppHandle<R>) -> Result<ConnectionState> {
    Ok(app.tauros2().status())
}

#[command]
pub(crate) async fn create_publisher<R: Runtime>(
    app: AppHandle<R>,
    spec: TopicSpec,
) -> Result<EntityIdResponse> {
    let id = app.tauros2().create_publisher(spec).await?;
    Ok(EntityIdResponse { id })
}

#[command]
pub(crate) async fn publish_bytes<R: Runtime>(
    app: AppHandle<R>,
    request: Request<'_>,
) -> Result<()> {
    let raw = match request.body() {
        InvokeBody::Raw(bytes) => bytes,
        InvokeBody::Json(_) => {
            return Err(Error::InvalidPayload(
                "publish_bytes expects a binary InvokeBody::Raw frame".to_string(),
            ));
        }
    };

    let (publisher_id, payload) = decode_publish_frame(raw)?;
    app.tauros2().publish(publisher_id, payload).await
}

#[command]
pub(crate) async fn destroy_publisher<R: Runtime>(
    app: AppHandle<R>,
    publisher_id: EntityId,
) -> Result<()> {
    app.tauros2().destroy_publisher(publisher_id).await
}

#[command]
pub(crate) async fn create_subscriber<R: Runtime>(
    app: AppHandle<R>,
    spec: TopicSpec,
    options: Option<SubscribeOptions>,
    on_event: Channel<Response>,
) -> Result<EntityIdResponse> {
    let id = app
        .tauros2()
        .create_subscriber(
            spec,
            options.unwrap_or_default(),
            Arc::new(move |payload| {
                let _ = on_event.send(Response::new(payload.to_ipc_frame()));
            }),
        )
        .await?;
    Ok(EntityIdResponse { id })
}

#[command]
pub(crate) async fn destroy_subscriber<R: Runtime>(
    app: AppHandle<R>,
    subscription_id: EntityId,
) -> Result<()> {
    app.tauros2().destroy_subscriber(subscription_id).await
}

pub(crate) fn decode_publish_frame(raw: &[u8]) -> Result<(EntityId, RosPayload)> {
    if raw.len() < PUBLISH_FRAME_HEADER_LEN {
        return Err(Error::InvalidPayload(format!(
            "publish_bytes frame too short: expected at least {PUBLISH_FRAME_HEADER_LEN} bytes, got {}",
            raw.len()
        )));
    }

    let publisher_id =
        u64::from_le_bytes(raw[0..8].try_into().expect("slice length verified above"));
    let format_tag = raw[8];
    let payload_bytes = raw[9..].to_vec();
    let payload = RosPayload::from_tagged_bytes(format_tag, payload_bytes)
        .map_err(|msg| Error::InvalidPayload(msg.to_string()))?;

    Ok((publisher_id, payload))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::WireFormat;

    #[test]
    fn decodes_valid_publish_frame() {
        let mut frame = Vec::new();
        frame.extend_from_slice(&42u64.to_le_bytes());
        frame.push(WireFormat::Cdr.tag());
        frame.extend_from_slice(&[0x00, 0x01, 0x00, 0x00, 0x01]);

        let (id, payload) = decode_publish_frame(&frame).unwrap();
        assert_eq!(id, 42);
        assert_eq!(payload, RosPayload::Cdr(vec![0x00, 0x01, 0x00, 0x00, 0x01]));
    }

    #[test]
    fn rejects_short_or_unknown_tag_publish_frame() {
        assert!(decode_publish_frame(&[1, 2, 3]).is_err());

        let mut bad_tag = Vec::new();
        bad_tag.extend_from_slice(&1u64.to_le_bytes());
        bad_tag.push(99);
        assert!(decode_publish_frame(&bad_tag).is_err());
    }
}
