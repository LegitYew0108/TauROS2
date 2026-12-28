/**
 * REP-2016 `type_description_interfaces/msg/FieldType` base type IDs.
 *
 * Kept aligned with ROS 2 REP-2016 so Phase 2 RIHS01 hashing consumes the exact same IR.
 */
export const FIELD_TYPE_ID = {
  NESTED_TYPE: 1,
  INT8: 2,
  UINT8: 3,
  INT16: 4,
  UINT16: 5,
  INT32: 6,
  UINT32: 7,
  INT64: 8,
  UINT64: 9,
  FLOAT32: 10,
  FLOAT64: 11,
  LONG_DOUBLE: 12,
  CHAR: 13,
  WCHAR: 14,
  BOOL: 15,
  BYTE: 16,
  STRING: 17,
  WSTRING: 18,
  FIXED_STRING: 19,
  FIXED_WSTRING: 20,
  BOUNDED_STRING: 21,
  BOUNDED_WSTRING: 22,
  ARRAY_OFFSET: 48,
  BOUNDED_SEQUENCE_OFFSET: 96,
  UNBOUNDED_SEQUENCE_OFFSET: 144,
} as const

export type PrimitiveKind =
  | 'bool'
  | 'byte'
  | 'char'
  | 'int8'
  | 'uint8'
  | 'int16'
  | 'uint16'
  | 'int32'
  | 'uint32'
  | 'int64'
  | 'uint64'
  | 'float32'
  | 'float64'
  | 'string'
  | 'bounded_string'

export type PrimitiveFieldIr = {
  readonly kind: 'primitive'
  readonly primitive: PrimitiveKind
  readonly typeId: number
  readonly stringCapacity: number
}

export type NestedFieldIr = {
  readonly kind: 'nested'
  readonly rosType: string
  readonly schema: MsgSchema<MsgShape>
  readonly typeId: number
}

export type SequenceFieldIr = {
  readonly kind: 'sequence'
  readonly element: FieldIr
  readonly maxLength?: number
  readonly typeId: number
}

export type FixedArrayFieldIr = {
  readonly kind: 'fixed_array'
  readonly element: FieldIr
  readonly length: number
  readonly typeId: number
}

export type FieldIr =
  | PrimitiveFieldIr
  | NestedFieldIr
  | SequenceFieldIr
  | FixedArrayFieldIr

/**
 * Runtime schema metadata paired with a zero-cost compile-time TypeScript type tag.
 */
export type FieldSchema<T> = {
  readonly ir: FieldIr
  /** Phantom compile-time type tag (unused at runtime). */
  readonly _type?: T
}

export type MsgShape = Record<string, FieldSchema<any>>

export type InferField<F> = F extends FieldSchema<infer T> ? T : never

export type InferShape<S extends MsgShape> = {
  [K in keyof S]: InferField<S[K]>
}

/**
 * Extract the TypeScript value type from a `MsgSchema` or `FieldSchema`.
 */
export type Infer<M> =
  M extends MsgSchema<infer S>
    ? InferShape<S>
    : M extends FieldSchema<infer T>
      ? T
      : never

export type DefineMsgOptions = {
  /** Override derived DDS type name (e.g. `std_msgs::msg::dds_::String_`). */
  ddsType?: string
  /** Optional REP-2016 `RIHS01_...` type hash (auto-computed in Phase 2). */
  typeHash?: string
}

/**
 * Complete ROS 2 message schema supporting TS type inference, nested composition,
 * XCDR1 binary encoding/decoding, and JSON encoding/decoding.
 */
export type MsgSchema<S extends MsgShape = MsgShape> = FieldSchema<InferShape<S>> & {
  readonly rosType: string
  readonly ddsType: string
  readonly shape: S
  readonly typeHash?: string
  encodeCdr(value: InferShape<S>): Uint8Array
  decodeCdr(bytes: Uint8Array): InferShape<S>
  encodeJson(value: InferShape<S>): string
  decodeJson(json: string): InferShape<S>
}
