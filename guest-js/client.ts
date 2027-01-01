import { Channel, invoke } from '@tauri-apps/api/core'

import type { InferShape, MsgSchema, MsgShape } from './schema/types'

export type WireFormat = 'cdr' | 'json'

export type ZenohMode = 'client' | 'peer'

export type RmwZenohDistro = 'humble' | 'jazzy_plus'

export type TransportConfig =
  | {
      kind: 'rmw_zenoh'
      endpoints?: string[]
      mode?: ZenohMode
      domainId?: number
      namespace?: string
      nodeName?: string
      distro?: RmwZenohDistro
    }
  | {
      kind: 'zenoh_bridge_ros2dds'
      endpoints?: string[]
      mode?: ZenohMode
      scope?: string | null
    }
  | {
      kind: 'rosbridge_ws'
      url: string
      reconnectIntervalMs?: number
    }

export type QosReliability = 'system_default' | 'reliable' | 'best_effort'
export type QosDurability = 'system_default' | 'transient_local' | 'volatile'
export type QosHistory = 'system_default' | 'keep_last' | 'keep_all'

export type QosProfile = {
  reliability?: QosReliability
  durability?: QosDurability
  history?: QosHistory
  depth?: number
}

export type TopicSpec = {
  topicName: string
  rosType: string
  ddsType?: string
  typeHash?: string
  qos?: QosProfile
}

export type SubscribeOptions = {
  throttleMs?: number
  latestOnly?: boolean
}

export type ConnectResponse = {
  wireFormat: WireFormat
  sessionId: string
}

export type ConnectionState =
  | { state: 'disconnected' }
  | { state: 'connecting' }
  | { state: 'connected'; wireFormat: WireFormat; sessionId: string }
  | { state: 'error'; message: string }

export type EntityIdResponse = {
  id: number
}

export interface Publisher<T> {
  readonly id: number
  readonly topicName: string
  publish(message: T): Promise<void>
  destroy(): Promise<void>
}

export interface Subscriber {
  readonly id: number
  readonly topicName: string
  destroy(): Promise<void>
}

const textEncoder = new TextEncoder()
const textDecoder = new TextDecoder()

const FORMAT_TAG_CDR = 0
const FORMAT_TAG_JSON = 1

export function wireFormatToTag(format: WireFormat): number {
  return format === 'cdr' ? FORMAT_TAG_CDR : FORMAT_TAG_JSON
}

export function tagToWireFormat(tag: number): WireFormat {
  if (tag === FORMAT_TAG_CDR) return 'cdr'
  if (tag === FORMAT_TAG_JSON) return 'json'
  throw new Error(`Unknown TauROS2 wire format tag: ${tag}`)
}

/**
 * Pack a binary publish frame for `plugin:tauros2|publish_bytes`:
 * `[0..8]: publisherId (u64 LE) | [8]: formatTag (u8) | [9..]: payloadBytes`.
 */
export function encodePublishFrame(
  publisherId: number,
  format: WireFormat,
  payloadBytes: Uint8Array,
): Uint8Array {
  const frame = new Uint8Array(9 + payloadBytes.byteLength)
  const view = new DataView(frame.buffer, frame.byteOffset, frame.byteLength)
  view.setBigUint64(0, BigInt(publisherId), true)
  frame[8] = wireFormatToTag(format)
  frame.set(payloadBytes, 9)
  return frame
}

/**
 * Unpack a binary subscriber event frame received via Tauri `Channel<ArrayBuffer>`:
 * `[0]: formatTag (u8) | [1..]: payloadBytes`.
 */
export function decodeSubscribeFrame(buffer: ArrayBuffer): {
  format: WireFormat
  payload: Uint8Array
} {
  if (buffer.byteLength < 1) {
    throw new Error('Received empty TauROS2 subscriber IPC frame')
  }
  const bytes = new Uint8Array(buffer)
  const format = tagToWireFormat(bytes[0])
  return {
    format,
    payload: bytes.subarray(1),
  }
}

/**
 * High-level frontend client for TauROS2 managing transport lifecycle and typed Pub/Sub handles.
 */
export class Tauros2Client {
  private _wireFormat: WireFormat = 'cdr'
  private _sessionId: string | null = null

  get wireFormat(): WireFormat {
    return this._wireFormat
  }

  get sessionId(): string | null {
    return this._sessionId
  }

  async connect(config: TransportConfig): Promise<ConnectResponse> {
    try {
      const res = await invoke<ConnectResponse>('plugin:tauros2|connect', { config })
      this._wireFormat = res.wireFormat
      this._sessionId = res.sessionId
      return res
    } catch (err) {
      this._sessionId = null
      throw err
    }
  }

  async disconnect(): Promise<void> {
    await invoke<void>('plugin:tauros2|disconnect')
    this._sessionId = null
  }

  async status(): Promise<ConnectionState> {
    const state = await invoke<ConnectionState>('plugin:tauros2|status')
    if (state.state === 'connected') {
      this._wireFormat = state.wireFormat
      this._sessionId = state.sessionId
    } else if (state.state === 'disconnected' || state.state === 'error') {
      this._sessionId = null
    }
    return state
  }

  async createPublisher<S extends MsgShape>(
    topicName: string,
    schema: MsgSchema<S>,
    qos?: QosProfile,
  ): Promise<Publisher<InferShape<S>>> {
    const spec: TopicSpec = {
      topicName,
      rosType: schema.rosType,
      ddsType: schema.ddsType,
      typeHash: schema.typeHash,
      qos,
    }
    const { id } = await invoke<EntityIdResponse>('plugin:tauros2|create_publisher', { spec })

    return {
      id,
      topicName,
      publish: async (message: InferShape<S>): Promise<void> => {
        const format = this._wireFormat
        const payloadBytes =
          format === 'cdr'
            ? schema.encodeCdr(message)
            : textEncoder.encode(schema.encodeJson(message))
        const frame = encodePublishFrame(id, format, payloadBytes)
        await invoke<void>('plugin:tauros2|publish_bytes', frame)
      },
      destroy: async (): Promise<void> => {
        await invoke<void>('plugin:tauros2|destroy_publisher', { publisherId: id })
      },
    }
  }

  async createSubscriber<S extends MsgShape>(
    topicName: string,
    schema: MsgSchema<S>,
    onMessage: (message: InferShape<S>) => void,
    options?: SubscribeOptions & { qos?: QosProfile; onError?: (err: unknown) => void },
  ): Promise<Subscriber> {
    const spec: TopicSpec = {
      topicName,
      rosType: schema.rosType,
      ddsType: schema.ddsType,
      typeHash: schema.typeHash,
      qos: options?.qos,
    }

    const subscribeOptions: SubscribeOptions | undefined =
      options?.throttleMs !== undefined || options?.latestOnly !== undefined
        ? {
            throttleMs: options.throttleMs,
            latestOnly: options.latestOnly,
          }
        : undefined

    const onEvent = new Channel<ArrayBuffer>((raw) => {
      try {
        const buffer =
          raw instanceof ArrayBuffer ? raw : new Uint8Array(raw as ArrayLike<number>).buffer
        const { format, payload } = decodeSubscribeFrame(buffer)
        const decoded =
          format === 'cdr'
            ? schema.decodeCdr(payload)
            : schema.decodeJson(textDecoder.decode(payload))
        onMessage(decoded)
      } catch (err) {
        if (options?.onError) {
          options.onError(err)
        } else {
          console.error('[TauROS2] Failed to decode incoming message:', err)
        }
      }
    })

    const { id } = await invoke<EntityIdResponse>('plugin:tauros2|create_subscriber', {
      spec,
      options: subscribeOptions,
      onEvent,
    })

    return {
      id,
      topicName,
      destroy: async (): Promise<void> => {
        await invoke<void>('plugin:tauros2|destroy_subscriber', { subscriptionId: id })
      },
    }
  }
}

export function createClient(): Tauros2Client {
  return new Tauros2Client()
}
