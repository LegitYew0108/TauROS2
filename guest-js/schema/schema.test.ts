import { describe, expect, expectTypeOf, it } from 'vitest'

import {
  defineMsg,
  Header,
  type Infer,
  type Joy,
  ros,
  rosTypeToDdsType,
  type Twist,
} from '../index'

describe('Schema DSL and TypeScript type inference', () => {
  it('infers primitive, bigint, nested, array, and fixedArray types accurately', () => {
    const UpdateKfsPosition = defineMsg('robohan_msgs/msg/UpdateKfsPosition', {
      mf_num: ros.uint8(),
      type: ros.uint8(),
    })

    const CustomPacket = defineMsg('robohan_msgs/msg/CustomPacket', {
      header: Header,
      active: ros.bool(),
      counter: ros.int64(),
      mask: ros.uint64(),
      values: ros.array(ros.float32()),
      cells: ros.fixedArray(ros.uint8(), 12),
      tag: ros.boundedString(32),
    })

    type KfsMsg = Infer<typeof UpdateKfsPosition>
    type PacketMsg = Infer<typeof CustomPacket>

    expectTypeOf<KfsMsg>().toEqualTypeOf<{
      mf_num: number
      type: number
    }>()

    expectTypeOf<PacketMsg>().toEqualTypeOf<{
      header: {
        stamp: { sec: number; nanosec: number }
        frame_id: string
      }
      active: boolean
      counter: bigint
      mask: bigint
      values: number[]
      cells: number[]
      tag: string
    }>()

    expectTypeOf<Infer<typeof Joy>>().toEqualTypeOf<{
      header: {
        stamp: { sec: number; nanosec: number }
        frame_id: string
      }
      axes: number[]
      buttons: number[]
    }>()

    expectTypeOf<Infer<typeof Twist>>().toEqualTypeOf<{
      linear: { x: number; y: number; z: number }
      angular: { x: number; y: number; z: number }
    }>()

    expect(UpdateKfsPosition.ddsType).toBe('robohan_msgs::msg::dds_::UpdateKfsPosition_')
    expect(CustomPacket.ddsType).toBe('robohan_msgs::msg::dds_::CustomPacket_')
  })

  it('converts ROS 2 types to DDS types cleanly', () => {
    expect(rosTypeToDdsType('std_msgs/msg/String')).toBe('std_msgs::msg::dds_::String_')
    expect(rosTypeToDdsType('sensor_msgs/msg/Joy')).toBe('sensor_msgs::msg::dds_::Joy_')
    expect(rosTypeToDdsType('std_msgs::msg::dds_::String_')).toBe('std_msgs::msg::dds_::String_')
  })

  it('rejects non-positive bounds for boundedString, boundedArray, and fixedArray', () => {
    expect(() => ros.boundedString(0)).toThrow(RangeError)
    expect(() => ros.boundedArray(ros.uint8(), -1)).toThrow(RangeError)
    expect(() => ros.fixedArray(ros.float32(), 0)).toThrow(RangeError)
  })
})
