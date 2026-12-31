import { invoke } from '@tauri-apps/api/core'

export async function ping(value: string): Promise<string | null> {
  return await invoke<{ value?: string }>('plugin:tauros2|ping', {
    payload: {
      value,
    },
  }).then((r) => (r.value ? r.value : null))
}

export { defineMsg, ros, rosTypeToDdsType } from './schema/primitives'
export { FIELD_TYPE_ID } from './schema/types'
export type {
  DefineMsgOptions,
  FieldIr,
  FieldSchema,
  FixedArrayFieldIr,
  Infer,
  InferField,
  InferShape,
  MsgSchema,
  MsgShape,
  NestedFieldIr,
  PrimitiveFieldIr,
  PrimitiveKind,
  SequenceFieldIr,
} from './schema/types'

export { decodeCdrMessage, encodeCdrMessage } from './codec/cdr'
export { decodeJsonMessage, encodeJsonMessage } from './codec/json'

export {
  Tauros2Client,
  createClient,
  decodeSubscribeFrame,
  encodePublishFrame,
  tagToWireFormat,
  wireFormatToTag,
} from './client'
export type {
  ConnectResponse,
  ConnectionState,
  EntityIdResponse,
  Publisher,
  QosDurability,
  QosHistory,
  QosProfile,
  QosReliability,
  RmwZenohDistro,
  SubscribeOptions,
  Subscriber,
  TopicSpec,
  TransportConfig,
  WireFormat,
  ZenohMode,
} from './client'

export {
  Duration,
  Empty,
  Float32,
  Float64,
  Header,
  Int16,
  Int32,
  Int64,
  Int8,
  Joy,
  MultiArrayDimension,
  MultiArrayLayout,
  Point,
  Pose,
  Quaternion,
  RosBool,
  RosString,
  Time,
  Twist,
  UInt16,
  UInt32,
  UInt64,
  UInt8,
  UInt8MultiArray,
  Vector3,
  builtinInterfaces,
  geometryMsgs,
  sensorMsgs,
  stdMsgs,
} from './std/index'
