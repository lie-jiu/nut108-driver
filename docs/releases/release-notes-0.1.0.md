# NUT108 Driver 0.1.0 发布说明（构建记录）

> 本文件只记录**本机这次构建**的产物、校验和与已知限制。真机完整验收仍未做完，
> 发布前请按 [verification-runbook.md](../verification-runbook.md) 走完 M5 清单。

## 1. 版本与环境

| 项 | 值 |
|---|---|
| 版本 | 0.1.0（`Cargo.toml` workspace + `tauri.conf.json` 同步） |
| 构建日期 | 2026-11-30 |
| 工具链 | Rust stable MSVC x86_64、Node 22.22.2、pnpm 11.25.0、tauri-cli 2.13.0 |
| 构建命令 | `cd crates/nut108-app && node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci` |
| 前端嵌入 | `--features custom-protocol`（CLI 自动带上）；校验方式见第 5 节 |

## 2. 产物

| 文件 | 大小 | SHA256 |
|---|---|---|
| `NUT108-Driver_0.1.0_x64_en-US.msi` | 5,488,640 B（5.23 MiB） | `c5cf31f8416180085b46afc7512efd54ce83e567b3c8712eb27f2f7ca982a041` |
| `nut108-app_0.1.0_x64.exe`（便携） | 13,616,640 B（12.98 MiB） | `2b4ae5058c4b639b336557e4af2c56bcb27dbbd7596477ea02200cd565481d2a` |
| `SHA256SUMS.txt` | — | 上面两行（`sha256sum -c` 已验证） |

本地产物目录：`release/0.1.0/`（`.gitignore` 已忽略 `release/`，不进仓库）。
原始路径：MSI 在 `target/release/bundle/msi/`，便携 exe 在 `target/release/`。

## 3. MSI 属性

从生成的 `target/release/wix/x64/main.wxs` 里读到：

- `Name="NUT108 Driver"`，`Version="0.1.0"`，`Manufacturer="lie-jiu"`
- `UpgradeCode="937b71b5-2cb6-5aef-a360-f05971b7892f"`（同产品后续版本升级靠它，**不要改**）
- `InstallScope="perMachine"` → 安装到 Program Files，需要管理员权限
- 语言 `en-US`（WiX 默认语言包；中文界面需另加 `zh-CN` 语言包）
- 快捷方式：桌面 + 开始菜单；图标来自 `crates/nut108-app/icons/icon.ico`（目前是占位图）
- 可执行文件是 **Windows GUI 子系统**（`main.rs` 的 `windows_subsystem = "windows"`），双击不弹 cmd 窗口

卸载：设置 → 应用 → NUT108 Driver，或用同一 MSI 的修复/卸载入口。用户方案在
`%LOCALAPPDATA%\nut108\profiles`，卸载不会删除（换机/重装可保留）。

## 4. 功能范围（0.1.0）

- 改键：5 层 × 147 矩阵槽位，109 键 VIA 风格 3D/2D 选中，写后逐键读回比对
- 宏：16 条 / 1380 字节缓冲，动作编辑与读回
- 灯效：效果 / 亮度 / 速度 / 颜色读写；逐键上色只写记录 0（固件渲染用的那条）
- 休眠：读写并读回校验
- 配置方案：保存/应用/重命名/复制/删除/导入/导出/恢复，应用前自动备份
- GUI：Tauri 2.13 + React 19 + R3F 9，系统原生文件对话框，单实例 + 托盘
- CLI：与 GUI 共用协议与错误语义（`nut108.exe`，不在 MSI 里，需单独分发）

## 5. 怎么确认「前端真的嵌进去了」

打包时最容易犯的错是漏掉 `custom-protocol`：那样 `tauri::is_dev()` 恒为 true，
exe 双击后仍去连 `http://localhost:1420`。

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9223" ./nut108-app_0.1.0_x64.exe &
node -e "fetch('http://127.0.0.1:9223/json/list').then(r=>r.json()).then(l=>console.log(l[0].url))"
# 期望：http://tauri.localhost/
# 若得到 http://localhost:1420/ → 构建漏了 custom-protocol
```

本机 2026-11-30 实测：`http://tauri.localhost/`，五页版本可渲染，关窗 474 ms 退出（历史口径）。2026-12-01 起关窗改为隐藏到托盘、托盘「退出」才结束进程；2026-12-02 起 UI 重构为单页键盘工作台，不再是多页导航。

### 5.1 打包版专属的三道 CSP 关卡（2026-11-30 踩过）

dev 构建没有 CSP（`devUrl` 是 Vite 自己发响应，Tauri 注不进头），所以这些问题**只在打包版暴露**：

| 现象 | 原因 | 修法 |
|---|---|---|
| 3D 一直「正在加载 3D 场景…」，最后提示 WebGL 上下文丢失 | drei 的 `useGLTF` 默认去 `https://www.gstatic.com/draco/...` 下载 Draco 解码器；`connect-src` 没列外网，下载失败，Suspense 永不 resolve；渲染器随后被销毁，`forceContextLoss()` 触发我们的监听，误报成上下文丢失 | 解码器改本地：`web/public/draco/`（来自 three 自带的 gltf 版），`useGLTF(MODEL_URL, "/draco/", false)` |
| 同上（第一阶段） | `script-src` 缺 `'wasm-unsafe-eval'`，WASM 编译被拒 | CSP 加 `'wasm-unsafe-eval'` |
| 同上（第二阶段） | 解码器在 **Blob Worker** 里跑，`worker-src` 缺 `blob:`，Worker 建不起来，解码永不完成 | CSP 加 `worker-src 'self' blob:` |
| GLB 加载 `Failed to fetch` | 显式写了 `connect-src` 后它不再继承 `default-src 'self'`，同源取模型/资源被拦 | `connect-src` 里补 `'self'` |

同类问题以后排查顺序：CDP 里看 `location.href` 是不是 `tauri.localhost` → 抓 console 的 CSP 报错 → 看 `performance.getEntriesByType('resource')` 里哪个资源没下来。

### 5.2 首轮打包后修的三处（2026-11-30 19:00）

| 现象 | 根因 | 修法 |
|---|---|---|
| 双击先弹一个 cmd 黑窗 | Rust bin 默认按 console 子系统链接 | `main.rs` 加 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`；PE 头 `Subsystem=2`（GUI）已验证 |
| 3D 一直「正在加载」→ 提示 WebGL 上下文丢失 | 见 5.1：Draco 解码器外网下载被 CSP 拦 → Suspense 不 resolve → 渲染器销毁时 `forceContextLoss()` 触发监听误报 | 解码器本地化 + CSP 补 `'wasm-unsafe-eval'` / `worker-src blob:` / `connect-src 'self'`；同时给 `webglcontextlost` 加「canvas 是否已移除」判定，避免正常卸载误报 |
| 键帽显示 `BACKS` / `LEFT_` / `APPLI` 这类半截词 | `shortKeyName` 5 字符硬截 | 加缩写表（BSPC / LSHFT / LCTRL / APP / PGUP / 符号键直接用 `[` `]` `;` 等），表外才截断且不留尾部下划线 |

## 6. 已知限制（发布前请看）

| 项 | 状态 |
|---|---|
| 干净 Windows 11 双击安装/卸载 | **未做**（本机只验证了便携 exe 启动与 MSI 生成） |
| 完整实机验收矩阵 | 见 plan.md §0 M4「仍未验」：取消弹窗真机零写帧、109 键全量逐键对照、低性能自动降级、Tab 焦点与 aria |
| 125% 缩放下 3D 清晰度、release 占用与 5 分钟 CPU 曲线 | 未测（布局采样已过） |
| MSI 安装范围 | perMachine（要管理员）；如要做免管理员安装，需改 WiX 模板/安装模式 |
| MSI 语言 | en-US；中文安装界面待补语言包 |
| 图标 | 占位图（`tools/gen/gen_icons.py` 生成），正式发布前替换 |
| WebView2 | 依赖系统自带运行时；安装包未内嵌/未做检测提示（M5 待办） |
| 代码签名 | 无 Authenticode 签名，SmartScreen 会拦一次 |
| 自动更新 | 未做（`tauri-plugin-updater` 计划在 M5 之后） |

## 7. 许可与源码

- 本程序以 **GPL-3.0-or-later** 发布，许可证全文见仓库 `LICENSE`。
- 移植了 [the-via/app](https://github.com/the-via/app) @ `75a7275`（GPL-3.0）的 3D 渲染代码与键帽 GLB 资产，
  清单与来源见 `THIRD_PARTY_NOTICES.md`。
- 对应源码：本仓库 0.1.0 版本提交（构建时 HEAD 即对应 commit），构建说明见 `docs/HANDOFF.md` §5。
- 便携版目录不附带源码；分发时请同时提供对应 commit 的源码归档。
