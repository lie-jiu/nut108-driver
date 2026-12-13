"""NUT108 流式灯效协议（SignalRGB 子集 + 自定义 compact 扩展）。

传输层：raw HID，usage page 0xFF60 / usage 0x61，报告 32 字节且**没有 report id**。
主机写 33 字节（0x00 + 32 字节负载），读 32 字节。

固件侧响应必须走 replaced_hid_send(response, 32)，长度严格等于 RAW_EPSIZE。
"""

# ---------------------------------------------------------------- 设备
VID = 0x342D
PID = 0xE554
USAGE_PAGE = 0xFF60
USAGE = 0x61

REPORT = 32
LEDS_PER_PACKET = 9          # 固件硬上限：led_count >= 10 直接回错误码

# ---------------------------------------------------------------- 灯数
LOGICAL_LEDS = 130           # 109 按键灯 + 21 侧灯条锚点
KEY_COUNT = 109
SIDE_START = 109
SIDE_END = 130
SIDE_COUNT = 21
ANCHOR_COUNT = 21            # compact 模式下的逻辑灯数

# ---------------------------------------------------------------- 命令
CMD_QMK_VERSION = 0x21
CMD_PROTOCOL_VERSION = 0x22
CMD_UNIQUE_ID = 0x23
CMD_STREAM = 0x24
CMD_ENABLE = 0x25
CMD_DISABLE = 0x26
CMD_TOTAL_LEDS = 0x27
CMD_FIRMWARE_TYPE = 0x28
CMD_COMPACT = 0x29           # 自定义：只推 21 颗锚点，键区由固件铺开

# 流式模式下帧不会被逐帧清空，所以主机只发变化的块（delta）
# 一帧全量 = ceil(130 / 9) = 15 包；compact 一帧 = ceil(21 / 9) = 3 包

# ---------------------------------------------------------------- 带宽
# 130 颗 WS2812 x 1.25us = 4.9ms，主循环因此约 5ms，raw HID 实测吞吐上限约 200 包/s。
# 30fps 全量 = 450 包/s（丢包），compact = 90 包/s（安全）。
PACKETS_PER_SEC_LIMIT = 200
