import { defineMsg, ros } from '../schema/primitives'

// ---------------------------------------------------------------------------
// builtin_interfaces
// ---------------------------------------------------------------------------

export const Time = defineMsg('builtin_interfaces/msg/Time', {
  sec: ros.int32(),
  nanosec: ros.uint32(),
})

export const Duration = defineMsg('builtin_interfaces/msg/Duration', {
  sec: ros.int32(),
  nanosec: ros.uint32(),
})

export const builtinInterfaces = {
  Time,
  Duration,
} as const

// ---------------------------------------------------------------------------
// std_msgs
// ---------------------------------------------------------------------------

export const Header = defineMsg('std_msgs/msg/Header', {
  stamp: Time,
  frame_id: ros.string(),
})

export const Empty = defineMsg('std_msgs/msg/Empty', {})

export const RosBool = defineMsg('std_msgs/msg/Bool', {
  data: ros.bool(),
})

export const RosString = defineMsg('std_msgs/msg/String', {
  data: ros.string(),
})

export const Int8 = defineMsg('std_msgs/msg/Int8', {
  data: ros.int8(),
})

export const UInt8 = defineMsg('std_msgs/msg/UInt8', {
  data: ros.uint8(),
})

export const Int16 = defineMsg('std_msgs/msg/Int16', {
  data: ros.int16(),
})

export const UInt16 = defineMsg('std_msgs/msg/UInt16', {
  data: ros.uint16(),
})

export const Int32 = defineMsg('std_msgs/msg/Int32', {
  data: ros.int32(),
})

export const UInt32 = defineMsg('std_msgs/msg/UInt32', {
  data: ros.uint32(),
})

export const Int64 = defineMsg('std_msgs/msg/Int64', {
  data: ros.int64(),
})

export const UInt64 = defineMsg('std_msgs/msg/UInt64', {
  data: ros.uint64(),
})

export const Float32 = defineMsg('std_msgs/msg/Float32', {
  data: ros.float32(),
})

export const Float64 = defineMsg('std_msgs/msg/Float64', {
  data: ros.float64(),
})

export const MultiArrayDimension = defineMsg('std_msgs/msg/MultiArrayDimension', {
  label: ros.string(),
  size: ros.uint32(),
  stride: ros.uint32(),
})

export const MultiArrayLayout = defineMsg('std_msgs/msg/MultiArrayLayout', {
  dim: ros.array(MultiArrayDimension),
  data_offset: ros.uint32(),
})

export const UInt8MultiArray = defineMsg('std_msgs/msg/UInt8MultiArray', {
  layout: MultiArrayLayout,
  data: ros.array(ros.uint8()),
})

export const stdMsgs = {
  Header,
  Empty,
  Bool: RosBool,
  String: RosString,
  Int8,
  UInt8,
  Int16,
  UInt16,
  Int32,
  UInt32,
  Int64,
  UInt64,
  Float32,
  Float64,
  MultiArrayDimension,
  MultiArrayLayout,
  UInt8MultiArray,
} as const

// ---------------------------------------------------------------------------
// geometry_msgs
// ---------------------------------------------------------------------------

export const Vector3 = defineMsg('geometry_msgs/msg/Vector3', {
  x: ros.float64(),
  y: ros.float64(),
  z: ros.float64(),
})

export const Point = defineMsg('geometry_msgs/msg/Point', {
  x: ros.float64(),
  y: ros.float64(),
  z: ros.float64(),
})

export const Quaternion = defineMsg('geometry_msgs/msg/Quaternion', {
  x: ros.float64(),
  y: ros.float64(),
  z: ros.float64(),
  w: ros.float64(),
})

export const Pose = defineMsg('geometry_msgs/msg/Pose', {
  position: Point,
  orientation: Quaternion,
})

export const Twist = defineMsg('geometry_msgs/msg/Twist', {
  linear: Vector3,
  angular: Vector3,
})

export const geometryMsgs = {
  Vector3,
  Point,
  Quaternion,
  Pose,
  Twist,
} as const

// ---------------------------------------------------------------------------
// sensor_msgs
// ---------------------------------------------------------------------------

export const Joy = defineMsg('sensor_msgs/msg/Joy', {
  header: Header,
  axes: ros.array(ros.float32()),
  buttons: ros.array(ros.int32()),
})

export const sensorMsgs = {
  Joy,
} as const
