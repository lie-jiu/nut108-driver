"""VIA 协议（固件协议版本 12）。

NUT108 是 QMK + VIA，键位与灯效参数都有标准命令，不需要逆向私有帧。
同一个 raw HID 接口（0xFF60/0x61）上，先由键盘的 via_command_kb() 尝试拦截
流式协议，未命中才交给 VIA 处理。

响应约定：response[0] <= 0xFF 视作成功（命令号回填），
0xFF 表示 unhandled，0xFE 表示错误。
"""

# ---------------------------------------------------------------- 顶层命令
ID_GET_PROTOCOL_VERSION = 0x01
ID_GET_KEYBOARD_VALUE = 0x02
ID_SET_KEYBOARD_VALUE = 0x03
ID_DYNAMIC_KEYMAP_GET_KEYCODE = 0x04
ID_DYNAMIC_KEYMAP_SET_KEYCODE = 0x05
ID_DYNAMIC_KEYMAP_RESET = 0x06
ID_CUSTOM_SET_VALUE = 0x07
ID_CUSTOM_GET_VALUE = 0x08
ID_CUSTOM_SAVE = 0x09
ID_EEPROM_RESET = 0x0A
ID_BOOTLOADER_JUMP = 0x0B      # 本固件未实现，进 DFU 走 QK_BOOT
ID_DYNAMIC_KEYMAP_MACRO_GET_COUNT = 0x0C
ID_DYNAMIC_KEYMAP_MACRO_GET_BUFFER_SIZE = 0x0D
ID_DYNAMIC_KEYMAP_MACRO_GET_BUFFER = 0x0E
ID_DYNAMIC_KEYMAP_MACRO_SET_BUFFER = 0x0F
ID_DYNAMIC_KEYMAP_GET_LAYER_COUNT = 0x11
ID_DYNAMIC_KEYMAP_GET_BUFFER = 0x12
ID_DYNAMIC_KEYMAP_SET_BUFFER = 0x13

RESPONSE_UNHANDLED = 0xFF
RESPONSE_ERROR = 0xFE

# ---------------------------------------------------------------- 键盘值
KEYBOARD_VALUE_UPTIME = 0x01
KEYBOARD_VALUE_LAYOUT_OPTIONS = 0x02
KEYBOARD_VALUE_SWITCH_MATRIX = 0x03
KEYBOARD_VALUE_FIRMWARE_VERSION = 0x04

# ---------------------------------------------------------------- custom channel
CH_CUSTOM = 0                 # 键盘自定义通道（wls 模块）
CH_QMK_RGB_MATRIX = 3         # quantum/via.c

# custom channel 3 = rgb_matrix
RGB_MATRIX_BRIGHTNESS = 1
RGB_MATRIX_EFFECT = 2         # 0 = 关闭
RGB_MATRIX_EFFECT_SPEED = 3
RGB_MATRIX_COLOR = 4          # value_data = [hue, sat]

# custom channel 0 = wls 键盘自定义（见 keyboards/leku/nut108/wls/wls.h）
KB_VALUE_SLEEP_TIMEOUT = 0x01
KB_VALUE_RGBREC_CHANNEL = 0x02
KB_VALUE_RGBREC_DATA = 0x03
KB_VALUE_RGBREC_BUFFER = 0x04

# ---------------------------------------------------------------- 矩阵
MATRIX_ROWS = 7
MATRIX_COLS = 21
LAYER_COUNT = 5

# ---------------------------------------------------------------- 目标
VID = 0x342D
PID = 0xE554
USAGE_PAGE = 0xFF60
USAGE = 0x61
REPORT = 32
