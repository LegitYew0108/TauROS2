import { beforeEach, describe, expect, expectTypeOf, it, vi } from 'vitest'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'
import { ping } from './index'

describe('tauri-plugin-tauros2-api baseline', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('invokes plugin:tauros2|ping and returns echoed value', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ value: 'pong' })

    const res = await ping('pong')

    expect(invoke).toHaveBeenCalledWith('plugin:tauros2|ping', {
      payload: { value: 'pong' },
    })
    expect(res).toBe('pong')
  })

  it('returns null when backend response value is omitted', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({})

    const res = await ping('empty')

    expect(res).toBeNull()
  })

  it('exposes expected TypeScript return type for ping', () => {
    expectTypeOf(ping).returns.toEqualTypeOf<Promise<string | null>>()
  })
})
