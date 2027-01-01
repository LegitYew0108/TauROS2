import { beforeEach, describe, expect, it, vi } from 'vitest'

const createdChannels: Array<{ onmessage?: (msg: unknown) => void }> = []

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class MockChannel<T> {
    onmessage?: (msg: T) => void
    constructor(onmessage?: (msg: T) => void) {
      this.onmessage = onmessage
      createdChannels.push(this as unknown as { onmessage?: (msg: unknown) => void })
    }
  },
}))

import { invoke } from '@tauri-apps/api/core'
import { createClient, decodeSubscribeFrame, encodePublishFrame, RosString } from './index'

describe('Tauros2Client binary IPC', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    createdChannels.length = 0
  })

  it('encodes publish_bytes binary frame with LE u64 publisherId, wireFormat tag, and CDR bytes', async () => {
    const client = createClient()

    vi.mocked(invoke).mockResolvedValueOnce({
      wireFormat: 'cdr',
      sessionId: 'mock-session',
    })
    const conn = await client.connect({
      kind: 'rmw_zenoh',
      mode: 'peer',
      domainId: 0,
      distro: 'humble',
    })
    expect(conn.wireFormat).toBe('cdr')
    expect(client.sessionId).toBe('mock-session')

    vi.mocked(invoke).mockResolvedValueOnce({ id: 7 })
    const pub = await client.createPublisher('/chatter', RosString)

    vi.mocked(invoke).mockResolvedValueOnce(undefined)
    await pub.publish({ data: 'hello' })

    const publishCall = vi.mocked(invoke).mock.calls[2]
    expect(publishCall[0]).toBe('plugin:tauros2|publish_bytes')
    const frame = publishCall[1] as Uint8Array
    expect(frame).toBeInstanceOf(Uint8Array)

    const dv = new DataView(frame.buffer, frame.byteOffset, frame.byteLength)
    expect(dv.getBigUint64(0, true)).toBe(7n)
    expect(frame[8]).toBe(0) // CDR tag
    expect(RosString.decodeCdr(frame.subarray(9))).toEqual({ data: 'hello' })
  })

  it('decodes incoming Channel<ArrayBuffer> frames and delivers typed messages to subscriber callback', async () => {
    const client = createClient()
    const received: Array<{ data: string }> = []

    vi.mocked(invoke).mockResolvedValueOnce({ id: 12 })
    const sub = await client.createSubscriber('/chatter', RosString, (msg) => received.push(msg), {
      throttleMs: 50,
      latestOnly: true,
    })
    expect(sub.id).toBe(12)
    expect(createdChannels).toHaveLength(1)

    const cdrBytes = RosString.encodeCdr({ data: 'from-ros2' })
    const frame = new Uint8Array(1 + cdrBytes.byteLength)
    frame[0] = 0 // CDR tag
    frame.set(cdrBytes, 1)

    createdChannels[0].onmessage?.(frame.buffer)
    expect(received).toEqual([{ data: 'from-ros2' }])

    vi.mocked(invoke).mockResolvedValueOnce(undefined)
    await sub.destroy()
    expect(invoke).toHaveBeenLastCalledWith('plugin:tauros2|destroy_subscriber', {
      subscriptionId: 12,
    })
  })

  it('clears cached sessionId when reconnect fails or status reports error', async () => {
    const client = createClient()

    vi.mocked(invoke).mockResolvedValueOnce({
      wireFormat: 'cdr',
      sessionId: 'session-1',
    })
    await client.connect({
      kind: 'rmw_zenoh',
      mode: 'peer',
      domainId: 0,
      distro: 'humble',
    })
    expect(client.sessionId).toBe('session-1')

    vi.mocked(invoke).mockRejectedValueOnce(new Error('connection failed'))
    await expect(
      client.connect({
        kind: 'rmw_zenoh',
        mode: 'client',
        endpoints: ['tcp/127.0.0.1:7447'],
      }),
    ).rejects.toThrow('connection failed')
    expect(client.sessionId).toBeNull()

    vi.mocked(invoke).mockResolvedValueOnce({
      wireFormat: 'cdr',
      sessionId: 'session-2',
    })
    await client.connect({
      kind: 'rmw_zenoh',
      mode: 'peer',
    })
    expect(client.sessionId).toBe('session-2')

    vi.mocked(invoke).mockResolvedValueOnce({
      state: 'error',
      message: 'connection lost',
    })
    const state = await client.status()
    expect(state).toEqual({ state: 'error', message: 'connection lost' })
    expect(client.sessionId).toBeNull()
  })

  it('roundtrips low-level frame helpers', () => {
    const payload = new Uint8Array([1, 2, 3, 4])
    const pubFrame = encodePublishFrame(12345, 'cdr', payload)
    expect(pubFrame.byteLength).toBe(13)

    const subBuf = new Uint8Array([0, 1, 2, 3, 4]).buffer
    const unpacked = decodeSubscribeFrame(subBuf)
    expect(unpacked.format).toBe('cdr')
    expect(Array.from(unpacked.payload)).toEqual([1, 2, 3, 4])
  })
})
