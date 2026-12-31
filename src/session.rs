use std::collections::HashMap;
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;

use crate::config::{ConnectionState, SubscribeOptions, TopicSpec, TransportConfig};
use crate::error::{Error, Result};
use crate::payload::{RosPayload, WireFormat};
use crate::transport::{
    DefaultTransportFactory, MessageSink, RawPublisher, RawSubscriber, RosTransport,
    TransportFactory,
};

/// Unique identifier for a managed publisher or subscriber entity.
pub type EntityId = u64;

/// Information returned when a transport connection succeeds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub wire_format: WireFormat,
    pub session_id: String,
}

struct PublisherRecord {
    spec: TopicSpec,
    handle: Option<Arc<dyn RawPublisher>>,
}

struct SubscriberRecord {
    spec: TopicSpec,
    sink: MessageSink,
    handle: Option<Box<dyn RawSubscriber>>,
    worker: Option<JoinHandle<()>>,
}

/// Registry holding all declared publishers and subscribers across transport reconnections.
#[derive(Default)]
pub struct EntityRegistry {
    publishers: HashMap<EntityId, PublisherRecord>,
    subscribers: HashMap<EntityId, SubscriberRecord>,
}

impl EntityRegistry {
    pub fn publisher_count(&self) -> usize {
        self.publishers.len()
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }
}

/// Manages the active [`RosTransport`] session, connection state, and automatic entity re-attachment.
pub struct SessionManager {
    factory: Arc<dyn TransportFactory>,
    lifecycle_lock: Mutex<()>,
    active_transport: RwLock<Option<Arc<dyn RosTransport>>>,
    registry: RwLock<EntityRegistry>,
    next_entity_id: AtomicU64,
    state_tx: watch::Sender<ConnectionState>,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    /// Create a [`SessionManager`] using the default production [`DefaultTransportFactory`].
    pub fn new() -> Self {
        Self::with_factory(Arc::new(DefaultTransportFactory))
    }

    /// Create a [`SessionManager`] with a custom [`TransportFactory`] (e.g. for mock testing).
    pub fn with_factory(factory: Arc<dyn TransportFactory>) -> Self {
        let (state_tx, _rx) = watch::channel(ConnectionState::Disconnected);
        Self {
            factory,
            lifecycle_lock: Mutex::new(()),
            active_transport: RwLock::new(None),
            registry: RwLock::new(EntityRegistry::default()),
            next_entity_id: AtomicU64::new(1),
            state_tx,
        }
    }

    /// Returns the current [`ConnectionState`].
    pub fn status(&self) -> ConnectionState {
        self.state_tx.borrow().clone()
    }

    /// Returns a [`watch::Receiver`] that notifies whenever [`ConnectionState`] changes.
    pub fn subscribe_status(&self) -> watch::Receiver<ConnectionState> {
        self.state_tx.subscribe()
    }

    /// Returns the active [`WireFormat`] if connected.
    pub fn active_wire_format(&self) -> Option<WireFormat> {
        self.active_transport
            .read()
            .ok()
            .and_then(|guard| guard.as_ref().map(|t| t.wire_format()))
    }

    /// Connect (or hot-swap) to a transport described by `config`.
    ///
    /// The new transport is opened and all registered publishers/subscribers in [`EntityRegistry`]
    /// are re-attached **before** the previous transport is closed, minimizing interruption.
    pub async fn connect(&self, config: TransportConfig) -> Result<ConnectionInfo> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let previous_state = self.status();
        let _ = self.state_tx.send(ConnectionState::Connecting);

        let new_transport = match self.factory.connect(&config).await {
            Ok(t) => t,
            Err(err) => {
                let _ = self.state_tx.send(ConnectionState::Error {
                    message: err.to_string(),
                });
                return Err(Error::Transport(err));
            }
        };

        // Snapshot registered specs and sinks without holding locks across awaits.
        let (pub_specs, sub_specs) = {
            let reg = self.registry.read().expect("registry lock poisoned");
            let pubs: Vec<_> = reg
                .publishers
                .iter()
                .map(|(&id, rec)| (id, rec.spec.clone()))
                .collect();
            let subs: Vec<_> = reg
                .subscribers
                .iter()
                .map(|(&id, rec)| (id, rec.spec.clone(), Arc::clone(&rec.sink)))
                .collect();
            (pubs, subs)
        };

        // Re-attach all registered entities on the new transport before swapping.
        let mut new_pubs: Vec<(EntityId, Arc<dyn RawPublisher>)> =
            Vec::with_capacity(pub_specs.len());
        let mut new_subs: Vec<(EntityId, Box<dyn RawSubscriber>)> =
            Vec::with_capacity(sub_specs.len());

        let attach_result: std::result::Result<(), crate::transport::TransportError> = async {
            for (id, spec) in &pub_specs {
                let handle = new_transport.create_publisher(spec).await?;
                new_pubs.push((*id, handle));
            }
            for (id, spec, sink) in sub_specs {
                let handle = new_transport.create_subscriber(&spec, sink).await?;
                new_subs.push((id, handle));
            }
            Ok(())
        }
        .await;

        if let Err(err) = attach_result {
            for (_, sub) in new_subs {
                let _ = sub.close().await;
            }
            let _ = new_transport.close().await;
            let _ = self.state_tx.send(previous_state);
            return Err(Error::Transport(err));
        }

        // Atomically swap handles and active transport.
        let mut old_subs: Vec<Box<dyn RawSubscriber>> = Vec::new();
        {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            for (id, handle) in new_pubs {
                if let Some(rec) = reg.publishers.get_mut(&id) {
                    rec.handle = Some(handle);
                }
            }
            for (id, handle) in new_subs {
                if let Some(rec) = reg.subscribers.get_mut(&id)
                    && let Some(old_sub) = rec.handle.replace(handle)
                {
                    old_subs.push(old_sub);
                }
            }
        }

        let old_transport = {
            let mut guard = self
                .active_transport
                .write()
                .expect("active_transport lock poisoned");
            guard.replace(Arc::clone(&new_transport))
        };

        let info = ConnectionInfo {
            wire_format: new_transport.wire_format(),
            session_id: new_transport.session_id(),
        };

        let _ = self.state_tx.send(ConnectionState::Connected {
            wire_format: info.wire_format,
            session_id: info.session_id.clone(),
        });

        // Cleanly close previous handles and transport after cutover completes.
        for old_sub in old_subs {
            let _ = old_sub.close().await;
        }
        if let Some(old) = old_transport {
            let _ = old.close().await;
        }

        Ok(info)
    }

    /// Disconnect the active transport while keeping registered entity specs intact for future reconnect.
    pub async fn disconnect(&self) -> Result<()> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let old_transport = {
            let mut guard = self
                .active_transport
                .write()
                .expect("active_transport lock poisoned");
            guard.take()
        };

        let mut old_subs: Vec<Box<dyn RawSubscriber>> = Vec::new();
        {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            for rec in reg.publishers.values_mut() {
                rec.handle = None;
            }
            for rec in reg.subscribers.values_mut() {
                if let Some(sub) = rec.handle.take() {
                    old_subs.push(sub);
                }
            }
        }

        let _ = self.state_tx.send(ConnectionState::Disconnected);

        for old_sub in old_subs {
            let _ = old_sub.close().await;
        }
        if let Some(old) = old_transport {
            old.close().await?;
        }

        Ok(())
    }

    /// Register a topic publisher and attach it immediately if a transport is active.
    pub async fn create_publisher(&self, spec: TopicSpec) -> Result<EntityId> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let transport = self
            .active_transport
            .read()
            .expect("active_transport lock poisoned")
            .clone();

        let handle = match transport {
            Some(t) => Some(t.create_publisher(&spec).await?),
            None => None,
        };

        let id = self.next_entity_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            reg.publishers.insert(id, PublisherRecord { spec, handle });
        }
        Ok(id)
    }

    /// Publish a [`RosPayload`] through a registered publisher.
    pub async fn publish(&self, publisher_id: EntityId, payload: RosPayload) -> Result<()> {
        let handle = {
            let reg = self.registry.read().expect("registry lock poisoned");
            let rec = reg
                .publishers
                .get(&publisher_id)
                .ok_or(Error::EntityNotFound(publisher_id))?;
            rec.handle.clone().ok_or(Error::NotConnected)?
        };

        handle.publish(payload).await?;
        Ok(())
    }

    /// Unregister and drop a publisher.
    pub async fn destroy_publisher(&self, publisher_id: EntityId) -> Result<()> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let removed = {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            reg.publishers.remove(&publisher_id)
        };

        if removed.is_none() {
            return Err(Error::EntityNotFound(publisher_id));
        }
        Ok(())
    }

    /// Register a topic subscriber with optional rate limiting (`throttle_ms` / `latest_only`) and
    /// attach it immediately if a transport is active.
    pub async fn create_subscriber(
        &self,
        spec: TopicSpec,
        options: SubscribeOptions,
        delivery: MessageSink,
    ) -> Result<EntityId> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let (sink, worker) = wrap_delivery_sink(delivery, options);

        let transport = self
            .active_transport
            .read()
            .expect("active_transport lock poisoned")
            .clone();

        let handle = match transport {
            Some(t) => match t.create_subscriber(&spec, Arc::clone(&sink)).await {
                Ok(sub) => Some(sub),
                Err(err) => {
                    if let Some(handle) = worker {
                        handle.abort();
                    }
                    return Err(Error::Transport(err));
                }
            },
            None => None,
        };

        let id = self.next_entity_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            reg.subscribers.insert(
                id,
                SubscriberRecord {
                    spec,
                    sink,
                    handle,
                    worker,
                },
            );
        }
        Ok(id)
    }

    /// Unregister and close a subscriber and stop its rate-control worker task if any.
    pub async fn destroy_subscriber(&self, subscription_id: EntityId) -> Result<()> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let removed = {
            let mut reg = self.registry.write().expect("registry lock poisoned");
            reg.subscribers.remove(&subscription_id)
        };

        match removed {
            Some(mut rec) => {
                if let Some(sub) = rec.handle.take() {
                    let _ = sub.close().await;
                }
                if let Some(worker) = rec.worker.take() {
                    worker.abort();
                }
                Ok(())
            }
            None => Err(Error::EntityNotFound(subscription_id)),
        }
    }
}

/// Wraps a delivery callback with optional `latest_only` / `throttle_ms` backpressure control.
fn wrap_delivery_sink(
    delivery: MessageSink,
    options: SubscribeOptions,
) -> (MessageSink, Option<JoinHandle<()>>) {
    let throttle = options
        .throttle_ms
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis);
    if throttle.is_none() && !options.latest_only {
        return (delivery, None);
    }

    let (tx, mut rx) = watch::channel::<Option<RosPayload>>(None);
    let sink: MessageSink = Arc::new(move |payload| {
        let _ = tx.send(Some(payload));
    });

    let worker = tokio::spawn(async move {
        while rx.changed().await.is_ok() {
            let latest = rx.borrow_and_update().clone();
            if let Some(payload) = latest {
                delivery(payload);
            }
            if let Some(interval) = throttle {
                tokio::time::sleep(interval).await;
            }
        }
    });

    (sink, Some(worker))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::config::{QosProfile, RmwZenohDistro, ZenohMode};
    use crate::transport::TransportError;

    struct MockTransportState {
        id: String,
        wire_format: WireFormat,
        closed: AtomicBool,
        published: StdMutex<Vec<(String, RosPayload)>>,
        subscribers: StdMutex<Vec<(String, MessageSink)>>,
        closed_subscribers: AtomicUsize,
    }

    impl MockTransportState {
        fn new(id: &str, wire_format: WireFormat) -> Arc<Self> {
            Arc::new(Self {
                id: id.to_string(),
                wire_format,
                closed: AtomicBool::new(false),
                published: StdMutex::new(Vec::new()),
                subscribers: StdMutex::new(Vec::new()),
                closed_subscribers: AtomicUsize::new(0),
            })
        }

        fn emit(&self, topic_name: &str, payload: RosPayload) {
            let subs = self.subscribers.lock().unwrap();
            for (topic, sink) in subs.iter() {
                if topic == topic_name {
                    sink(payload.clone());
                }
            }
        }
    }

    struct MockTransport {
        state: Arc<MockTransportState>,
    }

    struct MockPublisher {
        topic_name: String,
        state: Arc<MockTransportState>,
    }

    #[async_trait]
    impl RawPublisher for MockPublisher {
        async fn publish(&self, payload: RosPayload) -> std::result::Result<(), TransportError> {
            if self.state.closed.load(Ordering::SeqCst) {
                return Err(TransportError::Closed);
            }
            self.state
                .published
                .lock()
                .unwrap()
                .push((self.topic_name.clone(), payload));
            Ok(())
        }
    }

    struct MockSubscriber {
        state: Arc<MockTransportState>,
    }

    #[async_trait]
    impl RawSubscriber for MockSubscriber {
        async fn close(&self) -> std::result::Result<(), TransportError> {
            self.state.closed_subscribers.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[async_trait]
    impl RosTransport for MockTransport {
        fn wire_format(&self) -> WireFormat {
            self.state.wire_format
        }

        fn session_id(&self) -> String {
            self.state.id.clone()
        }

        async fn create_publisher(
            &self,
            spec: &TopicSpec,
        ) -> std::result::Result<Arc<dyn RawPublisher>, TransportError> {
            Ok(Arc::new(MockPublisher {
                topic_name: spec.normalized_topic_name(),
                state: Arc::clone(&self.state),
            }))
        }

        async fn create_subscriber(
            &self,
            spec: &TopicSpec,
            sink: MessageSink,
        ) -> std::result::Result<Box<dyn RawSubscriber>, TransportError> {
            self.state
                .subscribers
                .lock()
                .unwrap()
                .push((spec.normalized_topic_name(), sink));
            Ok(Box::new(MockSubscriber {
                state: Arc::clone(&self.state),
            }))
        }

        async fn close(&self) -> std::result::Result<(), TransportError> {
            self.state.closed.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    struct MockFactory {
        queue: StdMutex<Vec<Arc<MockTransportState>>>,
    }

    #[async_trait]
    impl TransportFactory for MockFactory {
        async fn connect(
            &self,
            _config: &TransportConfig,
        ) -> std::result::Result<Arc<dyn RosTransport>, TransportError> {
            let state = self.queue.lock().unwrap().remove(0);
            Ok(Arc::new(MockTransport { state }))
        }
    }

    fn dummy_config() -> TransportConfig {
        TransportConfig::RmwZenoh {
            endpoints: vec![],
            mode: ZenohMode::Peer,
            domain_id: 0,
            namespace: "/".to_string(),
            node_name: "test".to_string(),
            distro: RmwZenohDistro::Humble,
        }
    }

    fn sample_spec(topic: &str) -> TopicSpec {
        TopicSpec {
            topic_name: topic.to_string(),
            ros_type: "std_msgs/msg/String".to_string(),
            dds_type: None,
            type_hash: None,
            qos: QosProfile::default(),
        }
    }

    #[tokio::test]
    async fn hot_swap_reattaches_all_entities_and_closes_old_session() {
        let first = MockTransportState::new("session-1", WireFormat::Cdr);
        let second = MockTransportState::new("session-2", WireFormat::Cdr);

        let factory = Arc::new(MockFactory {
            queue: StdMutex::new(vec![Arc::clone(&first), Arc::clone(&second)]),
        });
        let manager = SessionManager::with_factory(factory);

        // Connect to first transport.
        let info1 = manager.connect(dummy_config()).await.unwrap();
        assert_eq!(info1.session_id, "session-1");
        assert_eq!(info1.wire_format, WireFormat::Cdr);

        // Register two publishers and two subscribers.
        let pub1 = manager
            .create_publisher(sample_spec("/topic_a"))
            .await
            .unwrap();
        let pub2 = manager
            .create_publisher(sample_spec("/topic_b"))
            .await
            .unwrap();

        let received_a = Arc::new(StdMutex::new(Vec::<RosPayload>::new()));
        let received_a_cb = Arc::clone(&received_a);
        let _sub1 = manager
            .create_subscriber(
                sample_spec("/topic_a"),
                SubscribeOptions::default(),
                Arc::new(move |p| received_a_cb.lock().unwrap().push(p)),
            )
            .await
            .unwrap();

        let received_b = Arc::new(StdMutex::new(Vec::<RosPayload>::new()));
        let received_b_cb = Arc::clone(&received_b);
        let _sub2 = manager
            .create_subscriber(
                sample_spec("/topic_b"),
                SubscribeOptions::default(),
                Arc::new(move |p| received_b_cb.lock().unwrap().push(p)),
            )
            .await
            .unwrap();

        // Publish on first transport.
        manager
            .publish(pub1, RosPayload::Cdr(vec![1, 2]))
            .await
            .unwrap();
        assert_eq!(first.published.lock().unwrap().len(), 1);
        assert_eq!(second.published.lock().unwrap().len(), 0);

        // Hot-swap to second transport.
        let info2 = manager.connect(dummy_config()).await.unwrap();
        assert_eq!(info2.session_id, "session-2");
        assert!(first.closed.load(Ordering::SeqCst));
        assert_eq!(first.closed_subscribers.load(Ordering::SeqCst), 2);
        assert!(!second.closed.load(Ordering::SeqCst));
        assert_eq!(second.subscribers.lock().unwrap().len(), 2);

        // Publishes now route through second transport.
        manager
            .publish(pub1, RosPayload::Cdr(vec![3, 4]))
            .await
            .unwrap();
        manager
            .publish(pub2, RosPayload::Cdr(vec![5, 6]))
            .await
            .unwrap();
        assert_eq!(second.published.lock().unwrap().len(), 2);

        // Incoming messages on second transport reach existing subscribers.
        second.emit("/topic_a", RosPayload::Cdr(vec![9]));
        second.emit("/topic_b", RosPayload::Cdr(vec![10]));
        assert_eq!(
            received_a.lock().unwrap().as_slice(),
            &[RosPayload::Cdr(vec![9])]
        );
        assert_eq!(
            received_b.lock().unwrap().as_slice(),
            &[RosPayload::Cdr(vec![10])]
        );
    }

    #[tokio::test]
    async fn throttled_subscriber_coalesces_burst_to_latest_value() {
        let first = MockTransportState::new("session-throttle", WireFormat::Cdr);
        let factory = Arc::new(MockFactory {
            queue: StdMutex::new(vec![Arc::clone(&first)]),
        });
        let manager = SessionManager::with_factory(factory);
        manager.connect(dummy_config()).await.unwrap();

        let received = Arc::new(StdMutex::new(Vec::<Vec<u8>>::new()));
        let received_cb = Arc::clone(&received);

        let sub_id = manager
            .create_subscriber(
                sample_spec("/burst"),
                SubscribeOptions {
                    throttle_ms: Some(40),
                    latest_only: true,
                },
                Arc::new(move |p| received_cb.lock().unwrap().push(p.into_bytes())),
            )
            .await
            .unwrap();

        // Let worker subscribe to watch channel before emitting.
        tokio::task::yield_now().await;

        for i in 0u8..20 {
            first.emit("/burst", RosPayload::Cdr(vec![i]));
        }

        tokio::time::sleep(Duration::from_millis(90)).await;

        let items = received.lock().unwrap().clone();
        assert!(!items.is_empty());
        assert!(
            items.len() < 20,
            "expected coalescing, got {} items",
            items.len()
        );
        assert_eq!(items.last().unwrap(), &vec![19u8]);

        manager.destroy_subscriber(sub_id).await.unwrap();
    }
}
