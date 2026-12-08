#!/bin/sh
# deb / rpm 安装后让 udev 规则对**已插入**的键盘立即生效。
#
# 为什么不靠 tauri 生成的 postinst：tauri 的 deb 打包只允许「追加」脚本，不给改
# 生成的 postinst 主体。`bundle.linux.deb.postInstallScript` 正好是这个追加口，
# 比计划 §8.2 里的「加 --install-udev 子命令」更省事：装包那一刻就把规则激活，
# 用户第一次打开界面就能连上键盘（DoD 里「首次安装无需手工配置」就是这一条）。
#
# 幂等、静默、永不失败：脚本报错会让 dpkg 留下半装状态，比规则晚生效糟得多。

set -e

if ! command -v udevadm >/dev/null 2>&1; then
    exit 0
fi

udevadm control --reload >/dev/null 2>&1 || true
# hidraw 这一路管应用模式；usb 这一路管 DFU（342d:dfa0 没有 hidraw 节点）
udevadm trigger --subsystem-match=hidraw --action=change >/dev/null 2>&1 || true
udevadm trigger --subsystem-match=usb --action=change >/dev/null 2>&1 || true

exit 0
