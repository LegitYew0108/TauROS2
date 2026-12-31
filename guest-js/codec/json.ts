import type { FieldIr, InferShape, MsgSchema, MsgShape } from '../schema/types'

/**
 * Serialize a ROS 2 message value to JSON text (prepared for rosbridge / WebSocket transport).
 */
export function encodeJsonMessage<S extends MsgShape>(
  schema: MsgSchema<S>,
  value: InferShape<S>,
): string {
  const plain = toJsonStruct(schema.shape, value as Record<string, unknown>)
  return JSON.stringify(plain)
}

/**
 * Deserialize a JSON text payload into a typed ROS 2 message value.
 */
export function decodeJsonMessage<S extends MsgShape>(
  schema: MsgSchema<S>,
  json: string,
): InferShape<S> {
  const parsed = JSON.parse(json) as Record<string, unknown>
  return fromJsonStruct(schema.shape, parsed) as InferShape<S>
}

function toJsonStruct(shape: MsgShape, value: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [key, field] of Object.entries(shape)) {
    out[key] = toJsonField(field.ir, value[key])
  }
  return out
}

function toJsonField(ir: FieldIr, value: unknown): unknown {
  switch (ir.kind) {
    case 'primitive':
      if (ir.primitive === 'int64' || ir.primitive === 'uint64') {
        const bi = typeof value === 'bigint' ? value : BigInt(value as number)
        if (bi >= BigInt(Number.MIN_SAFE_INTEGER) && bi <= BigInt(Number.MAX_SAFE_INTEGER)) {
          return Number(bi)
        }
        return bi.toString()
      }
      return value
    case 'nested':
      return toJsonStruct(ir.schema.shape, (value ?? {}) as Record<string, unknown>)
    case 'sequence':
    case 'fixed_array': {
      const arr = Array.isArray(value)
        ? value
        : ArrayBuffer.isView(value)
          ? Array.from(value as unknown as ArrayLike<unknown>)
          : []
      return arr.map((item) => toJsonField(ir.element, item))
    }
  }
}

function fromJsonStruct(shape: MsgShape, value: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [key, field] of Object.entries(shape)) {
    out[key] = fromJsonField(field.ir, value[key])
  }
  return out
}

function fromJsonField(ir: FieldIr, value: unknown): unknown {
  switch (ir.kind) {
    case 'primitive':
      if (ir.primitive === 'int64' || ir.primitive === 'uint64') {
        return typeof value === 'bigint' ? value : BigInt(value as string | number)
      }
      return value
    case 'nested':
      return fromJsonStruct(ir.schema.shape, (value ?? {}) as Record<string, unknown>)
    case 'sequence':
    case 'fixed_array': {
      // rosbridge_suite encodes uint8[] / byte[] as Base64 strings.
      if (
        typeof value === 'string' &&
        ir.element.kind === 'primitive' &&
        (ir.element.primitive === 'uint8' || ir.element.primitive === 'byte')
      ) {
        return decodeBase64ToBytes(value)
      }
      const arr = Array.isArray(value) ? value : []
      return arr.map((item) => fromJsonField(ir.element, item))
    }
  }
}

function decodeBase64ToBytes(b64: string): number[] {
  const binary = atob(b64)
  const out = new Array<number>(binary.length)
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i)
  }
  return out
}
