import { decodeCdrMessage, encodeCdrMessage } from '../codec/cdr'
import { decodeJsonMessage, encodeJsonMessage } from '../codec/json'
import {
  type DefineMsgOptions,
  FIELD_TYPE_ID,
  type FieldIr,
  type FieldSchema,
  type InferField,
  type InferShape,
  type MsgSchema,
  type MsgShape,
  type PrimitiveKind,
} from './types'

function primitiveField<T>(
  primitive: PrimitiveKind,
  typeId: number,
  stringCapacity = 0,
): FieldSchema<T> {
  return {
    ir: {
      kind: 'primitive',
      primitive,
      typeId,
      stringCapacity,
    },
  }
}

/**
 * Convert a ROS 2 interface type name (`"sensor_msgs/msg/Joy"`) into a DDS type name
 * (`"sensor_msgs::msg::dds_::Joy_"`).
 */
export function rosTypeToDdsType(rosType: string): string {
  if (rosType.includes('::dds_::')) {
    return rosType
  }
  const parts = rosType.split('/').filter((segment) => segment.length > 0)
  if (parts.length >= 2) {
    const typeName = parts.pop()
    if (typeName !== undefined) {
      return `${parts.join('::')}::dds_::${typeName}_`
    }
  }
  const replaced = rosType.replace(/\//g, '::')
  return replaced.endsWith('_') ? replaced : `${replaced}_`
}

function baseTypeIdForArray(elementIr: FieldIr): number {
  if (elementIr.kind === 'primitive' || elementIr.kind === 'nested') {
    return elementIr.typeId
  }
  throw new Error('Nested arrays of arrays are not directly representable in ROS 2 IDL')
}

/**
 * Zod-like field builders for defining ROS 2 message schemas in TypeScript.
 */
export const ros = {
  bool: (): FieldSchema<boolean> => primitiveField<boolean>('bool', FIELD_TYPE_ID.BOOL),
  byte: (): FieldSchema<number> => primitiveField<number>('byte', FIELD_TYPE_ID.BYTE),
  char: (): FieldSchema<number> => primitiveField<number>('char', FIELD_TYPE_ID.CHAR),
  int8: (): FieldSchema<number> => primitiveField<number>('int8', FIELD_TYPE_ID.INT8),
  uint8: (): FieldSchema<number> => primitiveField<number>('uint8', FIELD_TYPE_ID.UINT8),
  int16: (): FieldSchema<number> => primitiveField<number>('int16', FIELD_TYPE_ID.INT16),
  uint16: (): FieldSchema<number> => primitiveField<number>('uint16', FIELD_TYPE_ID.UINT16),
  int32: (): FieldSchema<number> => primitiveField<number>('int32', FIELD_TYPE_ID.INT32),
  uint32: (): FieldSchema<number> => primitiveField<number>('uint32', FIELD_TYPE_ID.UINT32),
  int64: (): FieldSchema<bigint> => primitiveField<bigint>('int64', FIELD_TYPE_ID.INT64),
  uint64: (): FieldSchema<bigint> => primitiveField<bigint>('uint64', FIELD_TYPE_ID.UINT64),
  float32: (): FieldSchema<number> => primitiveField<number>('float32', FIELD_TYPE_ID.FLOAT32),
  float64: (): FieldSchema<number> => primitiveField<number>('float64', FIELD_TYPE_ID.FLOAT64),
  string: (): FieldSchema<string> => primitiveField<string>('string', FIELD_TYPE_ID.STRING),
  boundedString: (maxLength: number): FieldSchema<string> => {
    if (!Number.isInteger(maxLength) || maxLength <= 0) {
      throw new RangeError(`boundedString maxLength must be a positive integer, got ${maxLength}`)
    }
    return primitiveField<string>('bounded_string', FIELD_TYPE_ID.BOUNDED_STRING, maxLength)
  },
  array: <F extends FieldSchema<unknown>>(element: F): FieldSchema<InferField<F>[]> => ({
    ir: {
      kind: 'sequence',
      element: element.ir,
      typeId: baseTypeIdForArray(element.ir) + FIELD_TYPE_ID.UNBOUNDED_SEQUENCE_OFFSET,
    },
  }),
  boundedArray: <F extends FieldSchema<unknown>>(
    element: F,
    maxLength: number,
  ): FieldSchema<InferField<F>[]> => {
    if (!Number.isInteger(maxLength) || maxLength <= 0) {
      throw new RangeError(`boundedArray maxLength must be a positive integer, got ${maxLength}`)
    }
    return {
      ir: {
        kind: 'sequence',
        element: element.ir,
        maxLength,
        typeId: baseTypeIdForArray(element.ir) + FIELD_TYPE_ID.BOUNDED_SEQUENCE_OFFSET,
      },
    }
  },
  fixedArray: <F extends FieldSchema<unknown>>(
    element: F,
    length: number,
  ): FieldSchema<InferField<F>[]> => {
    if (!Number.isInteger(length) || length <= 0) {
      throw new RangeError(`fixedArray length must be a positive integer, got ${length}`)
    }
    return {
      ir: {
        kind: 'fixed_array',
        element: element.ir,
        length,
        typeId: baseTypeIdForArray(element.ir) + FIELD_TYPE_ID.ARRAY_OFFSET,
      },
    }
  },
} as const

/**
 * Define a ROS 2 message schema with compile-time TypeScript type inference,
 * XCDR1 binary codec, JSON codec, and nested composition support.
 */
export function defineMsg<S extends MsgShape>(
  rosType: string,
  shape: S,
  options?: DefineMsgOptions,
): MsgSchema<S> {
  const ddsType = options?.ddsType ?? rosTypeToDdsType(rosType)

  const schema: MsgSchema<S> = {
    rosType,
    ddsType,
    shape,
    typeHash: options?.typeHash,
    ir: null as unknown as FieldIr,
    encodeCdr(value: InferShape<S>): Uint8Array {
      return encodeCdrMessage(schema, value)
    },
    decodeCdr(bytes: Uint8Array): InferShape<S> {
      return decodeCdrMessage(schema, bytes)
    },
    encodeJson(value: InferShape<S>): string {
      return encodeJsonMessage(schema, value)
    },
    decodeJson(json: string): InferShape<S> {
      return decodeJsonMessage(schema, json)
    },
  }

  // Self-referential nested IR lets any MsgSchema be embedded directly as a field in another MsgSchema.
  Object.defineProperty(schema, 'ir', {
    value: {
      kind: 'nested',
      rosType,
      schema: schema as unknown as MsgSchema<MsgShape>,
      typeId: FIELD_TYPE_ID.NESTED_TYPE,
    } satisfies FieldIr,
    enumerable: true,
    writable: false,
  })

  return schema
}
