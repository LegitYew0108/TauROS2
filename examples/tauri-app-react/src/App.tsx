import { useCallback, useEffect, useRef, useState } from 'react'
import {
  createClient,
  defineMsg,
  Header,
  Joy,
  ros,
  RosBool,
  RosString,
  type ConnectionState,
  type Infer,
  type MsgSchema,
  type MsgShape,
  type Publisher,
  type Subscriber,
  type TransportConfig,
  type ZenohMode,
} from 'tauri-plugin-tauros2-api'

// Custom ROS 2 message defined purely in frontend TS via TauROS2 Schema DSL
const Telemetry = defineMsg('example_msgs/msg/Telemetry', {
  header: Header,
  label: ros.string(),
  values: ros.array(ros.float32()),
  flags: ros.fixedArray(ros.uint8(), 4),
})

type TransportKind = 'rmw_zenoh' | 'zenoh_bridge_ros2dds'
type SchemaId = 'string' | 'bool' | 'joy' | 'telemetry'

const SCHEMAS = {
  string: {
    id: 'string' as const,
    label: 'std_msgs/msg/String',
    defaultTopic: '/chatter',
    schema: RosString,
  },
  bool: {
    id: 'bool' as const,
    label: 'std_msgs/msg/Bool',
    defaultTopic: '/manual_mode',
    schema: RosBool,
  },
  joy: {
    id: 'joy' as const,
    label: 'sensor_msgs/msg/Joy',
    defaultTopic: '/r1/joy',
    schema: Joy,
  },
  telemetry: {
    id: 'telemetry' as const,
    label: 'example_msgs/msg/Telemetry (Custom DSL)',
    defaultTopic: '/tauros2/telemetry',
    schema: Telemetry,
  },
}

const SCHEMA_LIST = Object.values(SCHEMAS)

type ActivePublisher =
  | { key: string; schemaId: 'string'; handle: Publisher<Infer<typeof RosString>> }
  | { key: string; schemaId: 'bool'; handle: Publisher<Infer<typeof RosBool>> }
  | { key: string; schemaId: 'joy'; handle: Publisher<Infer<typeof Joy>> }
  | { key: string; schemaId: 'telemetry'; handle: Publisher<Infer<typeof Telemetry>> }

type ReceivedLogEntry = {
  id: string
  time: string
  topic: string
  rosType: string
  payload: string
}

const client = createClient()

export default function App() {
  // Connection config state
  const [transportKind, setTransportKind] = useState<TransportKind>('rmw_zenoh')
  const [zenohMode, setZenohMode] = useState<ZenohMode>('peer')
  const [endpointText, setEndpointText] = useState('')
  const [domainId, setDomainId] = useState('0')
  const [namespace, setNamespace] = useState('/')
  const [nodeName, setNodeName] = useState('tauros2_example')
  const [bridgeScope, setBridgeScope] = useState('')

  const [connectionState, setConnectionState] = useState<ConnectionState>({
    state: 'disconnected',
  })
  const [connectionError, setConnectionError] = useState('')
  const [connecting, setConnecting] = useState(false)

  // Pub/Sub schema & topic state
  const [selectedSchemaId, setSelectedSchemaId] = useState<SchemaId>('string')
  const [topicName, setTopicName] = useState('/chatter')

  // Publisher fields
  const [stringData, setStringData] = useState('Hello from TauROS2!')
  const [boolData, setBoolData] = useState(true)
  const [joyAxisX, setJoyAxisX] = useState('0.5')
  const [joyAxisY, setJoyAxisY] = useState('-0.25')
  const [joyButton0, setJoyButton0] = useState(1)
  const [telemetryLabel, setTelemetryLabel] = useState('arm_joint_1')
  const [telemetryValuesText, setTelemetryValuesText] = useState('1.25, -0.5, 3.14')
  const [telemetryFlagsText, setTelemetryFlagsText] = useState('1, 0, 1, 0')

  const [publishCount, setPublishCount] = useState(0)
  const [lastCdrBytes, setLastCdrBytes] = useState(0)
  const [publishError, setPublishError] = useState('')
  const [autoPublish, setAutoPublish] = useState(false)

  // Subscriber state
  const [throttleMs, setThrottleMs] = useState('0')
  const [latestOnly, setLatestOnly] = useState(false)
  const [isSubscribed, setIsSubscribed] = useState(false)
  const [subscriberTopic, setSubscriberTopic] = useState('')
  const [subscribeError, setSubscribeError] = useState('')
  const [receivedLogs, setReceivedLogs] = useState<ReceivedLogEntry[]>([])

  // Refs for handles & timer to avoid stale closures and ensure clean teardown
  const publisherRef = useRef<ActivePublisher | null>(null)
  const subscriberRef = useRef<Subscriber | null>(null)
  const autoTimerRef = useRef<ReturnType<typeof setInterval> | null>(null)
  const publishOnceRef = useRef<() => Promise<void>>(async () => {})

  const activeSchemaDef = SCHEMAS[selectedSchemaId]
  const isConnected = connectionState.state === 'connected'

  const stopAutoPublish = useCallback(() => {
    setAutoPublish(false)
    if (autoTimerRef.current !== null) {
      clearInterval(autoTimerRef.current)
      autoTimerRef.current = null
    }
  }, [])

  const teardownPublisher = useCallback(async () => {
    const active = publisherRef.current
    if (active) {
      publisherRef.current = null
      try {
        await active.handle.destroy()
      } catch {
        // Ignore teardown errors when already disconnected
      }
    }
  }, [])

  const teardownSubscriber = useCallback(async () => {
    const handle = subscriberRef.current
    if (handle) {
      subscriberRef.current = null
      setIsSubscribed(false)
      setSubscriberTopic('')
      try {
        await handle.destroy()
      } catch {
        // Ignore teardown errors
      }
    }
  }, [])

  useEffect(() => {
    return () => {
      if (autoTimerRef.current !== null) {
        clearInterval(autoTimerRef.current)
        autoTimerRef.current = null
      }
      void teardownPublisher()
      void teardownSubscriber()
    }
  }, [teardownPublisher, teardownSubscriber])

  function buildTransportConfig(): TransportConfig {
    const endpoints = endpointText
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s.length > 0)

    if (transportKind === 'rmw_zenoh') {
      return {
        kind: 'rmw_zenoh',
        mode: zenohMode,
        endpoints,
        domainId: Number(domainId) || 0,
        namespace: namespace || '/',
        nodeName: nodeName || 'tauros2_example',
        distro: 'humble',
      }
    }

    return {
      kind: 'zenoh_bridge_ros2dds',
      mode: zenohMode,
      endpoints,
      scope: bridgeScope.trim() ? bridgeScope.trim() : null,
    }
  }

  async function handleConnect() {
    stopAutoPublish()
    setConnectionError('')
    setConnecting(true)
    try {
      const res = await client.connect(buildTransportConfig())
      setConnectionState({
        state: 'connected',
        wireFormat: res.wireFormat,
        sessionId: res.sessionId,
      })
    } catch (err) {
      const message = String(err)
      setConnectionError(message)
      setConnectionState({ state: 'error', message })
    } finally {
      setConnecting(false)
    }
  }

  async function handleDisconnect() {
    stopAutoPublish()
    setConnectionError('')
    try {
      await client.disconnect()
      setConnectionState({ state: 'disconnected' })
    } catch (err) {
      setConnectionError(String(err))
    }
  }

  async function handleSchemaChange(newId: SchemaId) {
    stopAutoPublish()
    setSelectedSchemaId(newId)
    setTopicName(SCHEMAS[newId].defaultTopic)
    await teardownPublisher()
    await teardownSubscriber()
  }

  async function handlePublishOnce() {
    setPublishError('')
    try {
      const key = `${selectedSchemaId}::${topicName}`
      const nowMs = Date.now()
      const stamp = {
        sec: Math.floor(nowMs / 1000),
        nanosec: (nowMs % 1000) * 1_000_000,
      }

      switch (selectedSchemaId) {
        case 'string': {
          let active = publisherRef.current
          if (!active || active.key !== key || active.schemaId !== 'string') {
            await teardownPublisher()
            const handle = await client.createPublisher(topicName, RosString)
            active = { key, schemaId: 'string', handle }
            publisherRef.current = active
          }
          const msg = { data: stringData }
          setLastCdrBytes(RosString.encodeCdr(msg).byteLength)
          await active.handle.publish(msg)
          break
        }
        case 'bool': {
          let active = publisherRef.current
          if (!active || active.key !== key || active.schemaId !== 'bool') {
            await teardownPublisher()
            const handle = await client.createPublisher(topicName, RosBool)
            active = { key, schemaId: 'bool', handle }
            publisherRef.current = active
          }
          const msg = { data: Boolean(boolData) }
          setLastCdrBytes(RosBool.encodeCdr(msg).byteLength)
          await active.handle.publish(msg)
          break
        }
        case 'joy': {
          let active = publisherRef.current
          if (!active || active.key !== key || active.schemaId !== 'joy') {
            await teardownPublisher()
            const handle = await client.createPublisher(topicName, Joy)
            active = { key, schemaId: 'joy', handle }
            publisherRef.current = active
          }
          const msg = {
            header: { stamp, frame_id: 'joy_link' },
            axes: [Number(joyAxisX) || 0, Number(joyAxisY) || 0],
            buttons: [joyButton0 ? 1 : 0],
          }
          setLastCdrBytes(Joy.encodeCdr(msg).byteLength)
          await active.handle.publish(msg)
          break
        }
        case 'telemetry': {
          let active = publisherRef.current
          if (!active || active.key !== key || active.schemaId !== 'telemetry') {
            await teardownPublisher()
            const handle = await client.createPublisher(topicName, Telemetry)
            active = { key, schemaId: 'telemetry', handle }
            publisherRef.current = active
          }
          const values = telemetryValuesText
            .split(',')
            .map((s) => Number(s.trim()))
            .filter((n) => !Number.isNaN(n))
          const parsedFlags = telemetryFlagsText
            .split(',')
            .map((s) => Number(s.trim()) || 0)
          const flags = [0, 1, 2, 3].map((idx) => (parsedFlags[idx] ?? 0) & 0xff)
          const msg = {
            header: { stamp, frame_id: 'base_link' },
            label: telemetryLabel,
            values,
            flags,
          }
          setLastCdrBytes(Telemetry.encodeCdr(msg).byteLength)
          await active.handle.publish(msg)
          break
        }
      }

      setPublishCount((count) => count + 1)
    } catch (err) {
      setPublishError(String(err))
      stopAutoPublish()
    }
  }

  // Always point the ref at the latest render's handlePublishOnce so 1 Hz interval reads fresh inputs
  publishOnceRef.current = handlePublishOnce

  function toggleAutoPublish() {
    if (autoPublish) {
      stopAutoPublish()
      return
    }
    setAutoPublish(true)
    void publishOnceRef.current()
    autoTimerRef.current = setInterval(() => {
      void publishOnceRef.current()
    }, 1000)
  }

  async function subscribeWithSchema<S extends MsgShape>(
    targetTopic: string,
    schema: MsgSchema<S>,
  ): Promise<Subscriber> {
    const parsedThrottle = Number(throttleMs)
    return client.createSubscriber(
      targetTopic,
      schema,
      (msg) => {
        const entry: ReceivedLogEntry = {
          id: `${Date.now()}-${Math.random().toString(16).slice(2, 7)}`,
          time: new Date().toLocaleTimeString(),
          topic: targetTopic,
          rosType: schema.rosType,
          payload: JSON.stringify(
            msg,
            (_, v) => (typeof v === 'bigint' ? v.toString() : v),
            2,
          ),
        }
        setReceivedLogs((prev) => [entry, ...prev].slice(0, 50))
      },
      {
        throttleMs: parsedThrottle > 0 ? parsedThrottle : undefined,
        latestOnly: Boolean(latestOnly),
        onError: (err) => {
          setSubscribeError(String(err))
        },
      },
    )
  }

  async function handleSubscribeToggle() {
    setSubscribeError('')
    if (subscriberRef.current) {
      await teardownSubscriber()
      return
    }
    try {
      const targetTopic = topicName
      let handle: Subscriber
      switch (selectedSchemaId) {
        case 'string':
          handle = await subscribeWithSchema(targetTopic, RosString)
          break
        case 'bool':
          handle = await subscribeWithSchema(targetTopic, RosBool)
          break
        case 'joy':
          handle = await subscribeWithSchema(targetTopic, Joy)
          break
        case 'telemetry':
          handle = await subscribeWithSchema(targetTopic, Telemetry)
          break
      }
      subscriberRef.current = handle
      setIsSubscribed(true)
      setSubscriberTopic(targetTopic)
    } catch (err) {
      setSubscribeError(String(err))
    }
  }

  const badgeClassName = [
    'badge',
    isConnected ? 'connected' : '',
    connectionState.state === 'error' ? 'error' : '',
  ]
    .filter(Boolean)
    .join(' ')

  return (
    <main className="page">
      <header className="header">
        <div>
          <h1>TauROS2 Pub/Sub Example (React)</h1>
          <p className="subtitle">
            Tauri v2 + Zenoh (<code>rmw_zenoh_cpp</code> / <code>zenoh-bridge-ros2dds</code>) +
            TypeScript Schema DSL
          </p>
        </div>
        <div className={badgeClassName}>
          {connectionState.state === 'connected'
            ? `Connected · ${connectionState.wireFormat.toUpperCase()}`
            : connectionState.state === 'error'
              ? 'Error'
              : 'Disconnected'}
        </div>
      </header>

      <section className="card">
        <div className="card-header">
          <h2>1. Transport Connection</h2>
          {connectionState.state === 'connected' && (
            <span className="meta">
              Session: <code>{connectionState.sessionId.slice(0, 12)}…</code>
            </span>
          )}
        </div>

        <div className="grid-form">
          <label>
            <span>Transport</span>
            <select
              value={transportKind}
              onChange={(e) => setTransportKind(e.target.value as TransportKind)}
            >
              <option value="rmw_zenoh">rmw_zenoh_cpp (Humble)</option>
              <option value="zenoh_bridge_ros2dds">zenoh-bridge-ros2dds</option>
            </select>
          </label>

          <label>
            <span>Zenoh Mode</span>
            <select
              value={zenohMode}
              onChange={(e) => setZenohMode(e.target.value as ZenohMode)}
            >
              <option value="peer">peer (standalone loopback / P2P)</option>
              <option value="client">client (connect to router/bridge)</option>
            </select>
          </label>

          <label className="span-2">
            <span>Endpoints (comma-separated, optional in peer mode)</span>
            <input
              type="text"
              value={endpointText}
              onChange={(e) => setEndpointText(e.target.value)}
              placeholder="e.g. tcp/127.0.0.1:7447"
            />
          </label>

          {transportKind === 'rmw_zenoh' ? (
            <>
              <label>
                <span>ROS_DOMAIN_ID</span>
                <input
                  type="number"
                  min={0}
                  max={232}
                  value={domainId}
                  onChange={(e) => setDomainId(e.target.value)}
                />
              </label>
              <label>
                <span>Namespace</span>
                <input
                  type="text"
                  value={namespace}
                  onChange={(e) => setNamespace(e.target.value)}
                  placeholder="/"
                />
              </label>
              <label className="span-2">
                <span>Node Name</span>
                <input
                  type="text"
                  value={nodeName}
                  onChange={(e) => setNodeName(e.target.value)}
                  placeholder="tauros2_example"
                />
              </label>
            </>
          ) : (
            <label className="span-2">
              <span>Bridge Scope / Namespace (optional)</span>
              <input
                type="text"
                value={bridgeScope}
                onChange={(e) => setBridgeScope(e.target.value)}
                placeholder="e.g. /bot1 (blank for root)"
              />
            </label>
          )}
        </div>

        <div className="actions">
          <button
            type="button"
            className="primary"
            onClick={() => void handleConnect()}
            disabled={connecting}
          >
            {connecting ? 'Connecting…' : isConnected ? 'Reconnect' : 'Connect'}
          </button>
          <button
            type="button"
            onClick={() => void handleDisconnect()}
            disabled={!isConnected || connecting}
          >
            Disconnect
          </button>
          <span className="hint">
            Tip: Leave <strong>peer</strong> + empty endpoint to test live Zenoh CDR Pub/Sub
            locally without an external router.
          </span>
        </div>

        {connectionError && <p className="error-box">{connectionError}</p>}
      </section>

      <section className="card">
        <div className="card-header">
          <h2>2. Message Schema &amp; Topic</h2>
          <span className="meta">
            DDS: <code>{activeSchemaDef.schema.ddsType}</code>
          </span>
        </div>
        <div className="grid-form">
          <label className="span-2">
            <span>Message Type</span>
            <select
              value={selectedSchemaId}
              onChange={(e) => void handleSchemaChange(e.target.value as SchemaId)}
            >
              {SCHEMA_LIST.map((def) => (
                <option key={def.id} value={def.id}>
                  {def.label}
                </option>
              ))}
            </select>
          </label>

          <label className="span-2">
            <span>Topic Name</span>
            <input
              type="text"
              value={topicName}
              onChange={(e) => setTopicName(e.target.value)}
              placeholder="/chatter"
            />
          </label>
        </div>
      </section>

      <div className="split">
        <section className="card">
          <div className="card-header">
            <h2>3. Publisher</h2>
            <span className="meta">
              Sent: {publishCount} ({lastCdrBytes} B CDR)
            </span>
          </div>

          {selectedSchemaId === 'string' && (
            <label className="field">
              <span>data (string)</span>
              <input
                type="text"
                value={stringData}
                onChange={(e) => setStringData(e.target.value)}
              />
            </label>
          )}

          {selectedSchemaId === 'bool' && (
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={boolData}
                onChange={(e) => setBoolData(e.target.checked)}
              />
              <span>data = {boolData ? 'true' : 'false'}</span>
            </label>
          )}

          {selectedSchemaId === 'joy' && (
            <div className="grid-form">
              <label>
                <span>axes[0]</span>
                <input
                  type="number"
                  step="0.1"
                  value={joyAxisX}
                  onChange={(e) => setJoyAxisX(e.target.value)}
                />
              </label>
              <label>
                <span>axes[1]</span>
                <input
                  type="number"
                  step="0.1"
                  value={joyAxisY}
                  onChange={(e) => setJoyAxisY(e.target.value)}
                />
              </label>
              <label className="checkbox-field span-2">
                <input
                  type="checkbox"
                  checked={joyButton0 === 1}
                  onChange={(e) => setJoyButton0(e.target.checked ? 1 : 0)}
                />
                <span>buttons[0] = {joyButton0}</span>
              </label>
            </div>
          )}

          {selectedSchemaId === 'telemetry' && (
            <div className="stack">
              <label className="field">
                <span>label (string)</span>
                <input
                  type="text"
                  value={telemetryLabel}
                  onChange={(e) => setTelemetryLabel(e.target.value)}
                />
              </label>
              <label className="field">
                <span>values (float32[], comma-separated)</span>
                <input
                  type="text"
                  value={telemetryValuesText}
                  onChange={(e) => setTelemetryValuesText(e.target.value)}
                />
              </label>
              <label className="field">
                <span>flags (uint8[4], 4 comma-separated bytes)</span>
                <input
                  type="text"
                  value={telemetryFlagsText}
                  onChange={(e) => setTelemetryFlagsText(e.target.value)}
                />
              </label>
            </div>
          )}

          <div className="actions">
            <button
              type="button"
              className="primary"
              onClick={() => void handlePublishOnce()}
              disabled={!isConnected}
            >
              Publish Once
            </button>
            <button
              type="button"
              onClick={toggleAutoPublish}
              disabled={!isConnected && !autoPublish}
            >
              {autoPublish ? 'Stop 1 Hz Auto-Publish' : 'Start 1 Hz Auto-Publish'}
            </button>
          </div>

          {publishError && <p className="error-box">{publishError}</p>}
        </section>

        <section className="card">
          <div className="card-header">
            <h2>4. Subscriber</h2>
            <span className="meta">
              {isSubscribed ? (
                <>
                  Listening on <code>{subscriberTopic}</code>
                </>
              ) : (
                'Idle'
              )}
            </span>
          </div>

          <div className="grid-form">
            <label>
              <span>Throttle (ms, 0 = off)</span>
              <input
                type="number"
                min={0}
                step={50}
                value={throttleMs}
                onChange={(e) => setThrottleMs(e.target.value)}
                disabled={isSubscribed}
              />
            </label>
            <label className="checkbox-field align-end">
              <input
                type="checkbox"
                checked={latestOnly}
                onChange={(e) => setLatestOnly(e.target.checked)}
                disabled={isSubscribed}
              />
              <span>Latest-only coalescing</span>
            </label>
          </div>

          <div className="actions">
            <button
              type="button"
              className="primary"
              onClick={() => void handleSubscribeToggle()}
            >
              {isSubscribed ? 'Unsubscribe' : 'Subscribe'}
            </button>
            <button
              type="button"
              onClick={() => setReceivedLogs([])}
              disabled={receivedLogs.length === 0}
            >
              Clear Log
            </button>
          </div>

          {subscribeError && <p className="error-box">{subscribeError}</p>}

          <div className="log-list">
            {receivedLogs.length === 0 ? (
              <p className="empty-log">
                No messages received yet. Click Subscribe, then Publish!
              </p>
            ) : (
              receivedLogs.map((item) => (
                <article key={item.id} className="log-item">
                  <div className="log-head">
                    <span className="log-time">{item.time}</span>
                    <code>{item.topic}</code>
                    <span className="log-type">{item.rosType}</span>
                  </div>
                  <pre>{item.payload}</pre>
                </article>
              ))
            )}
          </div>
        </section>
      </div>
    </main>
  )
}
