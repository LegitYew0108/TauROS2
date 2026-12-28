import { describe, expect, it } from 'vitest'

import {
  defineMsg,
  Empty,
  Header,
  Joy,
  ros,
  RosBool,
  RosString,
  Twist,
} from '../index'

describe('XCDR1 binary codec', () => {
  it('encodes std_msgs/msg/String identically to ROS 2 FastCDR golden bytes', () => {
    const encoded = RosString.encodeCdr({ data: 'hello' })
    // 4-byte XCDR1 LE header (00 01 00 00) + uint32 length 6 (06 00 00 00) + "hello\0"
    expect(Array.from(encoded)).toEqual([
      0x00, 0x01, 0x00, 0x00,
      0x06, 0x00, 0x00, 0x00,
      0x68, 0x65, 0x6c, 0x6c, 0x6f, 0x00,
    ])
    expect(RosString.decodeCdr(encoded)).toEqual({ data: 'hello' })
  })

  it('handles empty strings and UTF-8 Japanese strings', () => {
    const emptyBytes = RosString.encodeCdr({ data: '' })
    // Header + uint32(1) + NUL byte
    expect(Array.from(emptyBytes)).toEqual([
      0x00, 0x01, 0x00, 0x00,
      0x01, 0x00, 0x00, 0x00,
      0x00,
    ])
    expect(RosString.decodeCdr(emptyBytes)).toEqual({ data: '' })

    const jpText = 'こんにちは TauROS2 🚀'
    const jpBytes = RosString.encodeCdr({ data: jpText })
    expect(RosString.decodeCdr(jpBytes)).toEqual({ data: jpText })
  })

  it('encodes std_msgs/msg/Bool and std_msgs/msg/Empty cleanly', () => {
    const bTrue = RosBool.encodeCdr({ data: true })
    expect(Array.from(bTrue)).toEqual([0x00, 0x01, 0x00, 0x00, 0x01])
    expect(RosBool.decodeCdr(bTrue)).toEqual({ data: true })

    const bFalse = RosBool.encodeCdr({ data: false })
    expect(Array.from(bFalse)).toEqual([0x00, 0x01, 0x00, 0x00, 0x00])
    expect(RosBool.decodeCdr(bFalse)).toEqual({ data: false })

    const empty = Empty.encodeCdr({})
    expect(Array.from(empty)).toEqual([0x00, 0x01, 0x00, 0x00, 0x00])
    expect(Empty.decodeCdr(empty)).toEqual({})
  })

  it('respects 4-byte and 8-byte alignment in mixed structs', () => {
    const Mixed = defineMsg('test_msgs/msg/Mixed', {
      flag: ros.uint8(),
      precise: ros.float64(),
      tiny: ros.int8(),
      label: ros.string(),
      big_signed: ros.int64(),
      big_unsigned: ros.uint64(),
      flags: ros.array(ros.bool()),
      empty_nums: ros.array(ros.float64()),
    })

    const input = {
      flag: 7,
      precise: Math.PI,
      tiny: -42,
      label: 'aligned',
      big_signed: -9007199254740993n,
      big_unsigned: 18446744073709551615n,
      flags: [true, false, true, true],
      empty_nums: [],
    }

    const bytes = Mixed.encodeCdr(input)
    // Verify 8-byte alignment after 1-byte `flag` (relative to 4-byte origin):
    // offset 4 = flag(7), offsets 5..11 = 7 bytes padding, offset 12..19 = float64(PI)
    expect(bytes[4]).toBe(7)
    expect(Array.from(bytes.slice(5, 12))).toEqual([0, 0, 0, 0, 0, 0, 0])
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    expect(dv.getFloat64(12, true)).toBe(Math.PI)

    expect(Mixed.decodeCdr(bytes)).toEqual(input)
  })

  it('roundtrips sensor_msgs/msg/Joy and geometry_msgs/msg/Twist', () => {
    const joyMsg = {
      header: {
        stamp: { sec: 1700000000, nanosec: 123456789 },
        frame_id: 'joy_link',
      },
      axes: [0.5, -0.25, 1.0, 0.0],
      buttons: [0, 1, 0, 1, 1],
    }

    const joyBytes = Joy.encodeCdr(joyMsg)
    expect(Joy.decodeCdr(joyBytes)).toEqual(joyMsg)

    const twistMsg = {
      linear: { x: 1.5, y: -0.5, z: 0.0 },
      angular: { x: 0.0, y: 0.0, z: 0.75 },
    }
    const twistBytes = Twist.encodeCdr(twistMsg)
    expect(Twist.decodeCdr(twistBytes)).toEqual(twistMsg)
  })

  it('handles fixedArray, boundedArray, boundedString, and nested structs', () => {
    const CustomPacket = defineMsg('robohan_msgs/msg/CustomPacket', {
      header: Header,
      values: ros.boundedArray(ros.float32(), 4),
      cells: ros.fixedArray(ros.uint8(), 4),
      tag: ros.boundedString(8),
    })

    const msg = {
      header: {
        stamp: { sec: 42, nanosec: 99 },
        frame_id: 'base_link',
      },
      values: [1.5, -2.5],
      cells: [10, 20, 30, 40],
      tag: 'ok',
    }

    const bytes = CustomPacket.encodeCdr(msg)
    expect(CustomPacket.decodeCdr(bytes)).toEqual(msg)

    // Validation on bounds / fixed length
    expect(() =>
      CustomPacket.encodeCdr({ ...msg, cells: [1, 2, 3] }),
    ).toThrow(RangeError)
    expect(() =>
      CustomPacket.encodeCdr({ ...msg, values: [1, 2, 3, 4, 5] }),
    ).toThrow(RangeError)
    expect(() =>
      CustomPacket.encodeCdr({ ...msg, tag: '123456789' }),
    ).toThrow(RangeError)
  })

  it('supports JSON codec roundtrip including bigint and Base64 uint8[] decoding', () => {
    const BlobMsg = defineMsg('test_msgs/msg/Blob', {
      id: ros.uint64(),
      payload: ros.array(ros.uint8()),
    })

    const original = {
      id: 9007199254740999n,
      payload: [0xde, 0xad, 0xbe, 0xef],
    }

    const json = BlobMsg.encodeJson(original)
    expect(BlobMsg.decodeJson(json)).toEqual(original)

    // Simulate rosbridge Base64 encoding for uint8[]
    const rosbridgeJson = JSON.stringify({
      id: '9007199254740999',
      payload: btoa(String.fromCharCode(0xde, 0xad, 0xbe, 0xef)),
    })
    expect(BlobMsg.decodeJson(rosbridgeJson)).toEqual(original)
  })
})
