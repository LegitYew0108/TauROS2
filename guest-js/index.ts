import { invoke } from '@tauri-apps/api/core'

export async function ping(value: string): Promise<string | null> {
  return await invoke<{ value?: string }>('plugin:tauros2|ping', {
    payload: {
      value,
    },
  }).then((r) => (r.value ? r.value : null))
}

export type {
  ConnectionState,
  ConnectResponse,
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
  createClient,
  decodeSubscribeFrame,
  encodePublishFrame,
  Tauros2Client,
  tagToWireFormat,
  wireFormatToTag,
} from './client'
export { decodeCdrMessage, encodeCdrMessage } from './codec/cdr'
export { decodeJsonMessage, encodeJsonMessage } from './codec/json'
export { defineMsg, ros, rosTypeToDdsType } from './schema/primitives'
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
export { FIELD_TYPE_ID } from './schema/types'

export {
  builtinInterfaces,
  Duration,
  Empty,
  Float32,
  Float64,
  geometryMsgs,
  Header,
  Int8,
  Int16,
  Int32,
  Int64,
  Joy,
  MultiArrayDimension,
  MultiArrayLayout,
  Point,
  Pose,
  Quaternion,
  RosBool,
  RosString,
  sensorMsgs,
  stdMsgs,
  Time,
  Twist,
  UInt8,
  UInt8MultiArray,
  UInt16,
  UInt32,
  UInt64,
  Vector3,
} from './std/index'
