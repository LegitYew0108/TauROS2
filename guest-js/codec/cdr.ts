import { CdrReader, CdrWriter, EncapsulationKind } from '@foxglove/cdr'

import type { FieldIr, InferShape, MsgSchema, MsgShape } from '../schema/types'

const utf8Encoder = new TextEncoder()

/**
 * Serialize a ROS 2 message value into XCDR1 little-endian bytes (with 4-byte encapsulation header).
 */
export function encodeCdrMessage<S extends MsgShape>(
  schema: MsgSchema<S>,
  value: InferShape<S>,
): Uint8Array {
  const writer = new CdrWriter({ kind: EncapsulationKind.CDR_LE })
  writeStruct(writer, schema.shape, value as Record<string, unknown>)
  return writer.data
}

/**
 * Deserialize an XCDR1 byte buffer into a typed ROS 2 message value.
 */
export function decodeCdrMessage<S extends MsgShape>(
  schema: MsgSchema<S>,
  bytes: Uint8Array,
): InferShape<S> {
  const reader = new CdrReader(bytes)
  return readStruct(reader, schema.shape) as InferShape<S>
}

function writeStruct(
  writer: CdrWriter,
  shape: MsgShape,
  value: Record<string, unknown>,
): void {
  const entries = Object.entries(shape)
  // ROS 2 empty messages (e.g. std_msgs/msg/Empty) serialize as a single dummy uint8(0).
  if (entries.length === 0) {
    writer.uint8(0)
    return
  }

  for (const [key, field] of entries) {
    writeField(writer, field.ir, value[key], key)
  }
}

function readStruct(reader: CdrReader, shape: MsgShape): Record<string, unknown> {
  const entries = Object.entries(shape)
  if (entries.length === 0) {
    if (!reader.isAtEnd()) {
      reader.uint8()
    }
    return {}
  }

  const result: Record<string, unknown> = {}
  for (const [key, field] of entries) {
    result[key] = readField(reader, field.ir)
  }
  return result
}

function writeField(
  writer: CdrWriter,
  ir: FieldIr,
  value: unknown,
  path: string,
): void {
  switch (ir.kind) {
    case 'primitive':
      writePrimitive(writer, ir.primitive, ir.stringCapacity, value, path)
      return

    case 'nested':
      writeStruct(writer, ir.schema.shape, (value ?? {}) as Record<string, unknown>)
      return

    case 'sequence': {
      const list = toArrayLike(value, path)
      if (ir.maxLength !== undefined && list.length > ir.maxLength) {
        throw new RangeError(
          `Field "${path}" exceeds bounded sequence max length (${list.length} > ${ir.maxLength})`,
        )
      }
      writer.sequenceLength(list.length)
      writeElements(writer, ir.element, list, path)
      return
    }

    case 'fixed_array': {
      const list = toArrayLike(value, path)
      if (list.length !== ir.length) {
        throw new RangeError(
          `Field "${path}" requires fixed array length ${ir.length}, got ${list.length}`,
        )
      }
      writeElements(writer, ir.element, list, path)
      return
    }
  }
}

function writeElements(
  writer: CdrWriter,
  elementIr: FieldIr,
  list: ArrayLike<unknown>,
  path: string,
): void {
  if (list.length === 0) {
    return
  }

  if (elementIr.kind === 'primitive') {
    switch (elementIr.primitive) {
      case 'int8':
        writer.int8Array(list as Int8Array | number[], false)
        return
      case 'uint8':
      case 'byte':
      case 'char':
        writer.uint8Array(list as Uint8Array | number[], false)
        return
      case 'int16':
        writer.int16Array(list as Int16Array | number[], false)
        return
      case 'uint16':
        writer.uint16Array(list as Uint16Array | number[], false)
        return
      case 'int32':
        writer.int32Array(list as Int32Array | number[], false)
        return
      case 'uint32':
        writer.uint32Array(list as Uint32Array | number[], false)
        return
      case 'int64':
        writer.int64Array(list as BigInt64Array | bigint[], false)
        return
      case 'uint64':
        writer.uint64Array(list as BigUint64Array | bigint[], false)
        return
      case 'float32':
        writer.float32Array(list as Float32Array | number[], false)
        return
      case 'float64':
        writer.float64Array(list as Float64Array | number[], false)
        return
      default:
        break
    }
  }

  for (let i = 0; i < list.length; i++) {
    writeField(writer, elementIr, list[i], `${path}[${i}]`)
  }
}

function writePrimitive(
  writer: CdrWriter,
  primitive: string,
  stringCapacity: number,
  value: unknown,
  path: string,
): void {
  switch (primitive) {
    case 'bool':
      writer.uint8(value ? 1 : 0)
      return
    case 'int8':
      writer.int8(Number(value))
      return
    case 'uint8':
    case 'byte':
    case 'char':
      writer.uint8(Number(value))
      return
    case 'int16':
      writer.int16(Number(value))
      return
    case 'uint16':
      writer.uint16(Number(value))
      return
    case 'int32':
      writer.int32(Number(value))
      return
    case 'uint32':
      writer.uint32(Number(value))
      return
    case 'int64':
      writer.int64(typeof value === 'bigint' ? value : BigInt(value as number))
      return
    case 'uint64':
      writer.uint64(typeof value === 'bigint' ? value : BigInt(value as number))
      return
    case 'float32':
      writer.float32(Number(value))
      return
    case 'float64':
      writer.float64(Number(value))
      return
    case 'string':
    case 'bounded_string': {
      const text = String(value ?? '')
      if (primitive === 'bounded_string' && stringCapacity > 0) {
        const byteLen = utf8Encoder.encode(text).byteLength
        if (byteLen > stringCapacity) {
          throw new RangeError(
            `Field "${path}" exceeds bounded string capacity (${byteLen} > ${stringCapacity} bytes)`,
          )
        }
      }
      writer.string(text, true)
      return
    }
    default:
      throw new Error(`Unsupported CDR primitive "${primitive}" at "${path}"`)
  }
}

function readField(reader: CdrReader, ir: FieldIr): unknown {
  switch (ir.kind) {
    case 'primitive':
      return readPrimitive(reader, ir.primitive)

    case 'nested':
      return readStruct(reader, ir.schema.shape)

    case 'sequence': {
      const count = reader.sequenceLength()
      return readElements(reader, ir.element, count)
    }

    case 'fixed_array':
      return readElements(reader, ir.element, ir.length)
  }
}

function readElements(reader: CdrReader, elementIr: FieldIr, count: number): unknown[] {
  if (count === 0) {
    return []
  }

  if (elementIr.kind === 'primitive') {
    switch (elementIr.primitive) {
      case 'int8':
        return Array.from(reader.int8Array(count))
      case 'uint8':
      case 'byte':
      case 'char':
        return Array.from(reader.uint8Array(count))
      case 'int16':
        return Array.from(reader.int16Array(count))
      case 'uint16':
        return Array.from(reader.uint16Array(count))
      case 'int32':
        return Array.from(reader.int32Array(count))
      case 'uint32':
        return Array.from(reader.uint32Array(count))
      case 'int64':
        return Array.from(reader.int64Array(count))
      case 'uint64':
        return Array.from(reader.uint64Array(count))
      case 'float32':
        return Array.from(reader.float32Array(count))
      case 'float64':
        return Array.from(reader.float64Array(count))
      case 'string':
      case 'bounded_string':
        return reader.stringArray(count)
      default:
        break
    }
  }

  const out: unknown[] = new Array(count)
  for (let i = 0; i < count; i++) {
    out[i] = readField(reader, elementIr)
  }
  return out
}

function readPrimitive(reader: CdrReader, primitive: string): unknown {
  switch (primitive) {
    case 'bool':
      return reader.uint8() !== 0
    case 'int8':
      return reader.int8()
    case 'uint8':
    case 'byte':
    case 'char':
      return reader.uint8()
    case 'int16':
      return reader.int16()
    case 'uint16':
      return reader.uint16()
    case 'int32':
      return reader.int32()
    case 'uint32':
      return reader.uint32()
    case 'int64':
      return reader.int64()
    case 'uint64':
      return reader.uint64()
    case 'float32':
      return reader.float32()
    case 'float64':
      return reader.float64()
    case 'string':
    case 'bounded_string':
      return reader.string()
    default:
      throw new Error(`Unsupported CDR primitive "${primitive}"`)
  }
}

function toArrayLike(value: unknown, path: string): ArrayLike<unknown> {
  if (Array.isArray(value) || ArrayBuffer.isView(value)) {
    return value as unknown as ArrayLike<unknown>
  }
  throw new TypeError(`Field "${path}" expects an array or TypedArray`)
}
