# nut108-driver

WEIKAV / LEKU **NUT108** 三模机械键盘的主机侧驱动：改键、宏、灯效、逐键上色、配置方案、音乐律动、键位备份与固件刷写。

> 状态：**M0 / M1a / M1b / M2 / M3 全部完成**，M4（Profile + Tauri GUI）未开始。提交/推送状态以 `git status` 为准，文档不记录易漂移的哈希。
> 新会话从 [docs/HANDOFF.md](docs/HANDOFF.md) 开始：现状、真机事实、CLI 速查、剩余项与坑清单。
>
> 已有产物：官方基线与协议事实（`docs/baseline/`）、原始帧与布局/宏/RGB fixture（`fixtures/`）、Cargo 工作区 5 个 crate、React 19 + R3F 9 的 3D/2D spike（`web/`）、CI 与许可模板。真机已打通 `probe`、`keymap`、`macro`、`light`、`rgb`、`sleep`、`raw`、`watch` 全部 CLI；测试全绿，MSVC 与 GNU、stable 与 1.92 四组全绿。

## 本地构建

```bash
# Rust（Windows：需要 MSVC 链接器；无 MSVC 时用 GNU 目标，见 docs/plan.md §14.2）
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 前端
cd web && pnpm install && pnpm typecheck && pnpm build

# 重新生成布局映射与 trace（输入需从固定 commit 取，见 docs/baseline/sources.md）
python scripts/gen_layout_fixture.py --via nut108-via-v3.json \
  --led nut108_keyboard.json --signalrgb signalrgb.c \
  --out fixtures/layout/nut108-layout.json
python scripts/gen_traces.py
```

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/nut108-core` | 协议常量、强类型索引（147/230/130/109/21）、布局校验、键码/键位/宏/RGB codec、错误分类 |
| `crates/nut108-runtime` | actor 单命令写事务、握手/能力、hidapi 传输、文件租约、抓包旁路 |
| `crates/nut108-cli` | `nut108 probe/keymap/macro/light/rgb/sleep/raw/watch` |
| `crates/nut108-app` | Tauri 适配层（M4 接入） |
| `crates/nut108-audio` | v0.2 音频推送预算常量 |
| `web/` | React 19 + R3F 9 + Mantine 9；3D 懒加载、2D 回退 |
| `fixtures/` | 布局映射、原始帧（JSONL）、派生样本 |
| `docs/baseline/` | 官方 Web Driver 事实、来源哈希、trace 格式、索引推导 |
| `scripts/` | fixture 生成脚本（只读上游定义，仅产出派生数据） |

## 这是什么，不是什么

NUT108 本身就是 QMK + VIA；**基础配置由本仓库承载，同时保持 VIA 协议兼容**：

| 功能 | 版本 / 实现 |
|---|---|
| 连接、5 层改键、宏、灯效模式·亮度·速度·颜色 | **本仓库 v0.1**，与 VIA 协议兼容 |
| 逐键上色（厂商 `rgb_record`）：可读 4 通道，v0.1 只写通道 3 | **本仓库 v0.1** |
| 休眠、配置方案导入导出、设备信息 | **本仓库 v0.1** |
| 音乐律动（实时推流） | **本仓库 v0.2** |
| 固件刷写 / 回滚 / 整机备份 | **本仓库 v0.3** |

基础流程不再要求用户打开 VIA；[nut108-via](https://github.com/lie-jiu/nut108-via) 提供布局与键码定义，VIA 仍可作为高级配置和排障工具。两者共用 raw HID，同时打开时以安全失败和明确提示处理。CLI 的所有写入路径（`keymap/macro apply`、`macro reset --yes`、`light/sleep/rgb` 的 set/fill、任意 `raw` 帧）会在执行前向 stderr 提示关闭官方网页驱动：WebHID 占用无法自动检测，两边同写会互相覆盖；GUI 侧提示待 M4。

## 相关仓库

| 仓库 | 内容 |
|---|---|
| [nut108-via](https://github.com/lie-jiu/nut108-via) | VIA 键盘定义（109 键 row/col + 坐标 + 灯效菜单 + 21 个自定义键码） |
| [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) | QMK 固件补丁：`0x21`–`0x29` 流式灯效通道 + 预编译固件（含原厂回滚包） |

**仅音乐律动需要先刷 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 固件**；v0.1 的改键、宏、灯效和逐键上色应直接兼容原厂固件。

## 文档

| 文件 | 内容 |
|---|---|
| [docs/HANDOFF.md](docs/HANDOFF.md) | **新会话入口**：现状、真机事实、CLI、门禁、剩余项、坑清单 |
| [docs/baseline/m1b-results.md](docs/baseline/m1b-results.md) | 真机全部实测结论、抓包对拍与未决项 |
| [docs/design.md](docs/design.md) | 设计方案：现成方案调研、能力矩阵、协议边界、架构 |
| [docs/plan.md](docs/plan.md) | 实施计划：官方功能对标、crate 选型、仓库结构、M0–M8（M1 拆 a/b）里程碑与验收标准、风险 |
| [docs/business-logic.md](docs/business-logic.md) | 写事务、actor、索引映射、Profile 应用与错误语义 |
| [docs/ui-skeleton.md](docs/ui-skeleton.md) | 页面骨架、组件边界、前后端交互契约 |
| [prototypes/python/](prototypes/python/) | Python 历史骨架；协议常量可参考，完整算法以计划中固定的外部 commit 为准 |

## 技术栈（定案）

Rust 1.92（edition 2024，Tauri 2.13 MSRV；开发用 stable 1.100+）· `hidapi` 2.6 · `wasapi` 0.28（WASAPI 回环，v0.2）+ `rubato` 5.1（重采样）· `realfft` 3.5（v0.2）· `tauri` 2.13

GUI：React 19.3 + TypeScript 7 + Vite 8 + Mantine 9 + React Three Fiber 9 / Drei 10 / Three.js 0.187；Rust 独占 HID、协议、设备 actor 与配置安全，3D 键盘只负责展示和交互。VIA 只作交互参考：移植时保留几何/材质/UV，Redux 接线重写（详见 plan.md §5.2）。

`Cargo.lock` 与 `pnpm-lock.yaml` 均提交；依赖清单与备选方案见 [docs/plan.md §5](docs/plan.md)。

## License

本仓库主机代码采用 **GNU GPL v3.0**，Copyright © 2026 lie-jiu。固件部分（[nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb)）衍生自 QMK，为 GPL-2.0，作为独立作品分发；若未来随主机一起捆绑，需单独审查组合分发许可。
