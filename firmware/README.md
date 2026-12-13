# 内置固件（一键更新 / 一键还原）

这里的两份二进制是 **`nut108-signalrgb` 仓库的同步副本**，不是本仓库自己编译的产物。
它们被 `crates/nut108-dfu/src/catalog.rs` 在编译期 `include_bytes!` 嵌进 `nut108d.exe`，
所以界面上的「一键更新 / 一键还原官方固件」在**没有固件仓库、也没有网络**的机器上也能用。

| 文件 | 用途 | 大小 | SHA-256 |
|---|---|---:|---|
| `update.bin` | SignalRGB 自定义固件（律动、装饰灯、上色层），**正式版 69.2.1** | 69 692 B | `e2d31261…6d36978a7` |
| `stock.bin` | 厂商原厂固件（回滚到出厂行为） | 70 796 B | `60ae5d36…5797df7` |
| `manifest.json` | 版本 / 大小 / 哈希清单，界面与守护进程都读它 | — | — |

完整哈希以 `manifest.json` 为准；`node tools/firmware/sync-firmware.mjs --check` 会复算哈希，
并检查两份 bin 的向量表（像不像 WB32 应用区固件）。

## 怎么更新

```bash
# 在 nut108-driver 根目录；本地仓库正式版优先，缺了就从 GitHub 正式版下载
node tools/firmware/sync-firmware.mjs
node tools/firmware/sync-firmware.mjs --github                         # 强制取 GitHub 最新正式版
node tools/firmware/sync-firmware.mjs --repo D:/src/nut108-signalrgb   # 换一个固件仓库
node tools/firmware/sync-firmware.mjs --update path/to/fw.bin          # 指定更新包
node tools/firmware/sync-firmware.mjs --check                          # 只校验，不写（CI 门禁，不联网）
```

**只取正式版**：`-rc` 包只用于刷机验证，永远不会被内置或当作「可更新目标」。

同步脚本会：

1. 取 `dist/` 里版本最高的**正式版** `leku_nut108_signalrgb_vX.Y.Z.bin`（不带 `-rc`）；
2. 本地没有正式版时，从 GitHub `/releases/latest` 下载 bin 资产，并与同 release 的
   `SHA256SUMS.txt` **强制**对账——缺清单、缺该 bin 的条目、哈希不符，一律中止；
3. 落盘前再查向量表（初始 SP 落在 SRAM、Reset 落在应用区且带 Thumb 位），
   哈希自洽的错误页（404/502 HTML）在这里被拒，不会覆盖已有的好 `update.bin`；
4. 复制成 `update.bin` / `stock.bin` 并重写 `manifest.json`（`channel: stable`）。

**改完 `manifest.json` 或 bin 需要重新打包 `nut108d.exe`** —— 固件是编译期嵌入的。

## 运行时覆盖

需要临时换用别的固件（例如验证一个未发布的 rc 包）时，不必改仓库：

```bat
set NUT108_FIRMWARE_DIR=D:\firmware-test
```

该目录下要有同样的 `manifest.json` + bin。守护进程优先用它；**文件缺失、哈希与清单
不匹配、向量表不像 WB32 固件都会直接报错**，不会静默回退到内置固件 —— 刷机工具最不该
做的事就是「你以为刷的是 A，实际刷的是 B」。

哈希只能证明「文件没被改过」，证明不了「它是一份固件」，所以刷写前还要看一眼前 8 字节
（初始 SP 与 Reset 向量）。这条路闸挡的是最实际的坑：`curl` 拿到 404/502 页面被存成
`update.bin`，长度和哈希都能自洽。

## 版权

- `update.bin`：`nut108-signalrgb` 的构建产物，衍生自 QMK，GPL-2.0-or-later。
- `stock.bin`：厂商闭源二进制，版权归 WEIKAV / LEKU。随包内置**只为**让持有同型号设备的人
  能一键回滚，不是任何开源许可下的分发；请勿商用或再次分发。更稳妥的做法是刷机前自己用
  `wb32-dfu-updater_cli -U` 读回一份备份。
