<script>
  import { onDestroy } from 'svelte'
  import {
    createClient,
    defineMsg,
    Header,
    Joy,
    ros,
    RosBool,
    RosString,
  } from 'tauri-plugin-tauros2-api'

  // Custom ROS 2 message defined purely in frontend JS/TS via TauROS2 Schema DSL
  const Telemetry = defineMsg('example_msgs/msg/Telemetry', {
    header: Header,
    label: ros.string(),
    values: ros.array(ros.float32()),
    flags: ros.fixedArray(ros.uint8(), 4),
  })

  const SCHEMAS = {
    string: {
      id: 'string',
      label: 'std_msgs/msg/String',
      defaultTopic: '/chatter',
      schema: RosString,
    },
    bool: {
      id: 'bool',
      label: 'std_msgs/msg/Bool',
      defaultTopic: '/manual_mode',
      schema: RosBool,
    },
    joy: {
      id: 'joy',
      label: 'sensor_msgs/msg/Joy',
      defaultTopic: '/r1/joy',
      schema: Joy,
    },
    telemetry: {
      id: 'telemetry',
      label: 'example_msgs/msg/Telemetry (Custom DSL)',
      defaultTopic: '/tauros2/telemetry',
      schema: Telemetry,
    },
  }

  const client = createClient()

  // Connection config state
  let transportKind = $state('rmw_zenoh')
  let zenohMode = $state('peer')
  let endpointText = $state('')
  let domainId = $state(0)
  let namespace = $state('/')
  let nodeName = $state('tauros2_example')
  let bridgeScope = $state('')

  let connectionState = $state({ state: 'disconnected' })
  let connectionError = $state('')
  let connecting = $state(false)

  // Pub/Sub schema & topic state
  let selectedSchemaId = $state('string')
  let topicName = $state('/chatter')

  // Publisher fields
  let stringData = $state('Hello from TauROS2!')
  let boolData = $state(true)
  let joyAxisX = $state(0.5)
  let joyAxisY = $state(-0.25)
  let joyButton0 = $state(1)
  let telemetryLabel = $state('arm_joint_1')
  let telemetryValuesText = $state('1.25, -0.5, 3.14')
  let telemetryFlagsText = $state('1, 0, 1, 0')

  let publisherHandle = $state(null)
  let publisherKey = ''
  let publishCount = $state(0)
  let lastCdrBytes = $state(0)
  let publishError = $state('')
  let autoPublish = $state(false)
  let autoTimer = null

  // Subscriber state
  let throttleMs = $state(0)
  let latestOnly = $state(false)
  let subscriberHandle = $state(null)
  let subscriberTopic = $state('')
  let subscribeError = $state('')
  let receivedLogs = $state([])

  let activeSchemaDef = $derived(SCHEMAS[selectedSchemaId])
  let isConnected = $derived(connectionState.state === 'connected')

  function buildTransportConfig() {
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
    connectionError = ''
    connecting = true
    try {
      const res = await client.connect(buildTransportConfig())
      connectionState = {
        state: 'connected',
        wireFormat: res.wireFormat,
        sessionId: res.sessionId,
      }
    } catch (err) {
      connectionError = String(err)
      connectionState = { state: 'error', message: String(err) }
    } finally {
      connecting = false
    }
  }

  async function handleDisconnect() {
    stopAutoPublish()
    connectionError = ''
    try {
      await client.disconnect()
      connectionState = { state: 'disconnected' }
    } catch (err) {
      connectionError = String(err)
    }
  }

  async function onSchemaChange(newId) {
    stopAutoPublish()
    selectedSchemaId = newId
    topicName = SCHEMAS[newId].defaultTopic
    await teardownPublisher()
    await teardownSubscriber()
  }

  function buildCurrentMessage() {
    const nowMs = Date.now()
    const stamp = {
      sec: Math.floor(nowMs / 1000),
      nanosec: (nowMs % 1000) * 1_000_000,
    }

    switch (selectedSchemaId) {
      case 'string':
        return { data: stringData }
      case 'bool':
        return { data: Boolean(boolData) }
      case 'joy':
        return {
          header: { stamp, frame_id: 'joy_link' },
          axes: [Number(joyAxisX) || 0, Number(joyAxisY) || 0],
          buttons: [joyButton0 ? 1 : 0],
        }
      case 'telemetry': {
        const values = telemetryValuesText
          .split(',')
          .map((s) => Number(s.trim()))
          .filter((n) => !Number.isNaN(n))
        const parsedFlags = telemetryFlagsText
          .split(',')
          .map((s) => Number(s.trim()) || 0)
        const flags = [0, 1, 2, 3].map((idx) => (parsedFlags[idx] ?? 0) & 0xff)
        return {
          header: { stamp, frame_id: 'base_link' },
          label: telemetryLabel,
          values,
          flags,
        }
      }
      default:
        return { data: stringData }
    }
  }

  async function ensurePublisher() {
    const key = `${selectedSchemaId}::${topicName}`
    if (publisherHandle && publisherKey === key) {
      return publisherHandle
    }
    await teardownPublisher()
    publisherHandle = await client.createPublisher(topicName, activeSchemaDef.schema)
    publisherKey = key
    return publisherHandle
  }

  async function teardownPublisher() {
    if (publisherHandle) {
      const handle = publisherHandle
      publisherHandle = null
      publisherKey = ''
      try {
        await handle.destroy()
      } catch {
        // Ignore teardown errors when already disconnected
      }
    }
  }

  async function handlePublishOnce() {
    publishError = ''
    try {
      const pub = await ensurePublisher()
      const msg = buildCurrentMessage()
      lastCdrBytes = activeSchemaDef.schema.encodeCdr(msg).byteLength
      await pub.publish(msg)
      publishCount += 1
    } catch (err) {
      publishError = String(err)
      stopAutoPublish()
    }
  }

  function stopAutoPublish() {
    autoPublish = false
    if (autoTimer !== null) {
      clearInterval(autoTimer)
      autoTimer = null
    }
  }

  function toggleAutoPublish() {
    if (autoPublish) {
      stopAutoPublish()
      return
    }
    autoPublish = true
    handlePublishOnce()
    autoTimer = setInterval(() => {
      handlePublishOnce()
    }, 1000)
  }

  async function handleSubscribeToggle() {
    subscribeError = ''
    if (subscriberHandle) {
      await teardownSubscriber()
      return
    }
    try {
      const targetTopic = topicName
      const schema = activeSchemaDef.schema
      const opts = {
        throttleMs: Number(throttleMs) > 0 ? Number(throttleMs) : undefined,
        latestOnly: Boolean(latestOnly),
        onError: (err) => {
          subscribeError = String(err)
        },
      }
      subscriberHandle = await client.createSubscriber(
        targetTopic,
        schema,
        (msg) => {
          const entry = {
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
          receivedLogs = [entry, ...receivedLogs].slice(0, 50)
        },
        opts,
      )
      subscriberTopic = targetTopic
    } catch (err) {
      subscribeError = String(err)
    }
  }

  async function teardownSubscriber() {
    if (subscriberHandle) {
      const handle = subscriberHandle
      subscriberHandle = null
      subscriberTopic = ''
      try {
        await handle.destroy()
      } catch {
        // Ignore teardown errors
      }
    }
  }

  onDestroy(() => {
    stopAutoPublish()
    teardownPublisher()
    teardownSubscriber()
  })
</script>

<main class="page">
  <header class="header">
    <div>
      <h1>TauROS2 Pub/Sub Example (Svelte)</h1>
      <p class="subtitle">
        Tauri v2 + Zenoh (<code>rmw_zenoh_cpp</code> / <code>zenoh-bridge-ros2dds</code>) + TypeScript Schema DSL
      </p>
    </div>
    <div
      class={[
        'badge',
        isConnected && 'connected',
        connectionState.state === 'error' && 'error',
      ]}
    >
      {#if isConnected}
        Connected · {connectionState.wireFormat.toUpperCase()}
      {:else if connectionState.state === 'error'}
        Error
      {:else}
        Disconnected
      {/if}
    </div>
  </header>

  <section class="card">
    <div class="card-header">
      <h2>1. Transport Connection</h2>
      {#if isConnected}
        <span class="meta">Session: <code>{connectionState.sessionId.slice(0, 12)}…</code></span>
      {/if}
    </div>

    <div class="grid-form">
      <label>
        <span>Transport</span>
        <select bind:value={transportKind}>
          <option value="rmw_zenoh">rmw_zenoh_cpp (Humble)</option>
          <option value="zenoh_bridge_ros2dds">zenoh-bridge-ros2dds</option>
        </select>
      </label>

      <label>
        <span>Zenoh Mode</span>
        <select bind:value={zenohMode}>
          <option value="peer">peer (standalone loopback / P2P)</option>
          <option value="client">client (connect to router/bridge)</option>
        </select>
      </label>

      <label class="span-2">
        <span>Endpoints (comma-separated, optional in peer mode)</span>
        <input
          type="text"
          bind:value={endpointText}
          placeholder="e.g. tcp/127.0.0.1:7447"
        />
      </label>

      {#if transportKind === 'rmw_zenoh'}
        <label>
          <span>ROS_DOMAIN_ID</span>
          <input type="number" min="0" max="232" bind:value={domainId} />
        </label>
        <label>
          <span>Namespace</span>
          <input type="text" bind:value={namespace} placeholder="/" />
        </label>
        <label class="span-2">
          <span>Node Name</span>
          <input type="text" bind:value={nodeName} placeholder="tauros2_example" />
        </label>
      {:else}
        <label class="span-2">
          <span>Bridge Scope / Namespace (optional)</span>
          <input type="text" bind:value={bridgeScope} placeholder="e.g. /bot1 (blank for root)" />
        </label>
      {/if}
    </div>

    <div class="actions">
      <button class="primary" onclick={handleConnect} disabled={connecting}>
        {connecting ? 'Connecting…' : isConnected ? 'Reconnect' : 'Connect'}
      </button>
      <button onclick={handleDisconnect} disabled={!isConnected || connecting}>Disconnect</button>
      <span class="hint">
        Tip: Leave <strong>peer</strong> + empty endpoint to test live Zenoh CDR Pub/Sub locally without an external router.
      </span>
    </div>

    {#if connectionError}
      <p class="error-box">{connectionError}</p>
    {/if}
  </section>

  <section class="card">
    <div class="card-header">
      <h2>2. Message Schema & Topic</h2>
      <span class="meta">DDS: <code>{activeSchemaDef.schema.ddsType}</code></span>
    </div>
    <div class="grid-form">
      <label class="span-2">
        <span>Message Type</span>
        <select
          value={selectedSchemaId}
          onchange={(e) => onSchemaChange(e.currentTarget.value)}
        >
          {#each Object.values(SCHEMAS) as def}
            <option value={def.id}>{def.label}</option>
          {/each}
        </select>
      </label>

      <label class="span-2">
        <span>Topic Name</span>
        <input type="text" bind:value={topicName} placeholder="/chatter" />
      </label>
    </div>
  </section>

  <div class="split">
    <section class="card">
      <div class="card-header">
        <h2>3. Publisher</h2>
        <span class="meta">Sent: {publishCount} ({lastCdrBytes} B CDR)</span>
      </div>

      {#if selectedSchemaId === 'string'}
        <label class="field">
          <span>data (string)</span>
          <input type="text" bind:value={stringData} />
        </label>
      {:else if selectedSchemaId === 'bool'}
        <label class="checkbox-field">
          <input type="checkbox" bind:checked={boolData} />
          <span>data = {boolData ? 'true' : 'false'}</span>
        </label>
      {:else if selectedSchemaId === 'joy'}
        <div class="grid-form">
          <label>
            <span>axes[0]</span>
            <input type="number" step="0.1" bind:value={joyAxisX} />
          </label>
          <label>
            <span>axes[1]</span>
            <input type="number" step="0.1" bind:value={joyAxisY} />
          </label>
          <label class="checkbox-field span-2">
            <input
              type="checkbox"
              checked={joyButton0 === 1}
              onchange={(e) => (joyButton0 = e.currentTarget.checked ? 1 : 0)}
            />
            <span>buttons[0] = {joyButton0}</span>
          </label>
        </div>
      {:else if selectedSchemaId === 'telemetry'}
        <div class="stack">
          <label class="field">
            <span>label (string)</span>
            <input type="text" bind:value={telemetryLabel} />
          </label>
          <label class="field">
            <span>values (float32[], comma-separated)</span>
            <input type="text" bind:value={telemetryValuesText} />
          </label>
          <label class="field">
            <span>flags (uint8[4], 4 comma-separated bytes)</span>
            <input type="text" bind:value={telemetryFlagsText} />
          </label>
        </div>
      {/if}

      <div class="actions">
        <button class="primary" onclick={handlePublishOnce} disabled={!isConnected}>
          Publish Once
        </button>
        <button onclick={toggleAutoPublish} disabled={!isConnected && !autoPublish}>
          {autoPublish ? 'Stop 1 Hz Auto-Publish' : 'Start 1 Hz Auto-Publish'}
        </button>
      </div>

      {#if publishError}
        <p class="error-box">{publishError}</p>
      {/if}
    </section>

    <section class="card">
      <div class="card-header">
        <h2>4. Subscriber</h2>
        <span class="meta">
          {#if subscriberHandle}
            Listening on <code>{subscriberTopic}</code>
          {:else}
            Idle
          {/if}
        </span>
      </div>

      <div class="grid-form">
        <label>
          <span>Throttle (ms, 0 = off)</span>
          <input type="number" min="0" step="50" bind:value={throttleMs} disabled={!!subscriberHandle} />
        </label>
        <label class="checkbox-field align-end">
          <input type="checkbox" bind:checked={latestOnly} disabled={!!subscriberHandle} />
          <span>Latest-only coalescing</span>
        </label>
      </div>

      <div class="actions">
        <button class="primary" onclick={handleSubscribeToggle}>
          {subscriberHandle ? 'Unsubscribe' : 'Subscribe'}
        </button>
        <button onclick={() => (receivedLogs = [])} disabled={receivedLogs.length === 0}>
          Clear Log
        </button>
      </div>

      {#if subscribeError}
        <p class="error-box">{subscribeError}</p>
      {/if}

      <div class="log-list">
        {#if receivedLogs.length === 0}
          <p class="empty-log">No messages received yet. Click Subscribe, then Publish!</p>
        {:else}
          {#each receivedLogs as item (item.id)}
            <article class="log-item">
              <div class="log-head">
                <span class="log-time">{item.time}</span>
                <code>{item.topic}</code>
                <span class="log-type">{item.rosType}</span>
              </div>
              <pre>{item.payload}</pre>
            </article>
          {/each}
        {/if}
      </div>
    </section>
  </div>
</main>
