# GitHub Actions 计划（增量补齐，不重造轮子）

> 拟定日期：2026-12-05 · 状态：**P0 + P1 已实施**（实施与验收记录见 §8）
> 范围：只补「tag 驱动的出包与发布」，门禁保持现状。
> 一句话结论：`ci.yml` 的三段门禁已经够用，固件仓库 `build-firmware.yml` 已经有成熟的 tag / artifact / prerelease 骨架，本地 `tauri build` 命令也已验证。**本案只做增量拼接：在 `ci.yml` 内加一个 `release` job，把上述现成件接起来；不新建 workflow，不重写脚本，不引入替代工具。** 唯一替换项是发布步骤：用 `softprops/action-gh-release@v3` 代替手写 `gh release create`（评估见 §6）。

## 0. 做什么 / 不做什么

| 类别 | 内容 | 处理 |
|---|---|---|
| 做 | tag 触发出包：MSI + 便携 exe + `SHA256SUMS.txt` → artifact → GitHub Release | 新增 `ci.yml` 的 `release` job |
| 做 | 版本一致性校验：tag 版本 vs 三处版本文件 | 沿用固件仓库的 shell 校验模式 |
| 做 | prerelease 判定、Release Notes 指向已有发布说明 | 沿用固件仓库判定规则 |
| 不做 | 第二套 CI / 第二个 workflow 文件 | 门禁只在 `ci.yml`，release 作为其 job，天然 `needs` 全绿 |
| 不做 | 引入 `tauri-action` / `cargo-nextest` / `cargo-deny` / 自写打包脚本 | `tauri-action` 已完成评估，判定为负收益（§6）；其余门禁条目见 `plan.md §5.1`，尚未落地，不借本次顺手引入；打包继续用已验证的 tauri-cli 命令 |
| 不做 | 真机测试、GUI 点击、DFU 刷写进 CI | 真机 GUI 必须由烈酒手动启动，agent/CI 侧只做 CLI 与浏览器 mock |
| 不做 | 自动签名、自动更新、MSI 安装/卸载实测、中文语言包 | 属 `release-notes-0.3.0.md §5` 已知限制，另立计划 |

**「不重复造轮子」硬约束**：下表中的资产一律直接引用，禁止在 CI 里另写一份同功能脚本。

## 1. 已有资产盘点（直接复用）

| 资产 | 路径 | 现有能力 | 本次复用方式 |
|---|---|---|---|
| 主 CI | `.github/workflows/ci.yml` | rust（stable + 1.92 双工具链、MSVC、fmt/check/clippy/test、双 feature 组合）、web（typecheck/lint/test/build）、fixtures（Python 语法 + JSON 合法性） | 原地扩展，不新建 workflow |
| 固件发布骨架 | `nut108-signalrgb/.github/workflows/build-firmware.yml` | tag 版本解析、`*-*` 判预发行、`sha256sum > SHA256SUMS.txt`、`upload-artifact@v4`、`gh release create` | 复制**判定逻辑与产物约定**，不复制编译流程；发布动作改用本表的 action |
| 发布 action | `softprops/action-gh-release@v3`（3.0.5） | glob assets、`fail_on_unmatched_files`、`body_path`、上传重试、并发与小校验和文件修复 | 替换步骤 9 的手写 `gh release create`；重复 tag 保护另加前置检查 |
| 打包命令 | `docs/releases/release-notes-0.3.0.md §10` | `tauri build --bundles msi --ci -f tauri,custom-protocol` 已出 MSI + 便携 exe，内嵌校验通过 | 原样搬到 CI（CI 的 pnpm 正常，无需本机 `--config` 覆盖） |
| 版本锚点 | `Cargo.toml`、`crates/nut108-app/tauri.conf.json`、`web/package.json` | 三处均为 `0.3.0`；tag `v0.3.0` 已存在（指向 `316bc62`） | 作为校验输入；发版前由烈酒手动打新 tag |
| 发布说明模板 | `docs/releases/release-notes-0.3.0.md` | 产物表、SHA256、MSI 属性、已知限制、重打记录 | Release Notes 只做摘要 + 链接，不另写内容 |
| 交互冒烟 | `tools/ui/ui-smoke.mjs`（59 项） | mock 设备 + CDP，覆盖单页结构、灯效互斥、零写帧、抽屉、律动 | 阶段三试跑，不阻断（见 §4） |
| 门禁命令权威源 | `README.md` 本地构建段、`docs/HANDOFF.md` 坑清单 | `commands.rs` 需 `--features tauri`；`custom-protocol` 必需；`generate_context!` 要 `web/dist` | 直接引用，不重抄到新文档 |

## 2. 设计原则

1. **单门禁源**：`ci.yml` 是唯一门禁。`release` job 与 `rust` / `web` / `fixtures` 同文件，用 `needs: [rust, web, fixtures]` 保证全绿才发；不搞跨 workflow 的 `workflow_run` 编排。
2. **版本单一事实**：tag `vX.Y.Z` / `vX.Y.Z-rcN` 的 base 必须与三处版本文件一致（对齐固件仓库「tag 必须匹配 `signalrgb.h`」的口径）。预发行后缀**不写进**版本文件，避免 MSI 版本号带 `-rc1`。版本由步骤 4 校验，**不交给任何会自动推导 tag 的 action**。
3. **打包命令不翻译**：用 `node ../../web/node_modules/@tauri-apps/cli/tauri.js build ...`，与本机已验证命令一致。`tauri.conf.json` 的 `beforeBuildCommand: pnpm --dir ../web build` 在 CI 上由 `pnpm/action-setup` 提供的正常 pnpm 执行，不需要本机那套 shim 绕过。
4. **产物约定不动**：发布目录含 `SHA256SUMS.txt`，格式沿用固件仓库；MSI 与便携 exe 的命名沿用 `release-notes-0.3.0.md`（`NUT108 Driver_${VERSION}_x64_en-US.msi` / `nut108-app_${VERSION}_x64.exe`）。
5. **发布动作由人控制**：tag 由烈酒手动打、手动 push；CI 只负责构建与发布产物。不自动 commit、不自动 push、不自动改版本号。
6. **失败留证据**：artifact 用 `if: always()` 上传，即使打包失败也能看到日志与已生成文件；发布步骤开 `fail_on_unmatched_files`，产物缺失必须失败而不是静默发空包。

## 3. 工作流改造点

| 文件 | 改动 | 理由 |
|---|---|---|
| `.github/workflows/ci.yml` | `on.push` 增加 `tags: ['v*']` | tag push 触发同一套门禁 + release job |
| `.github/workflows/ci.yml` | 新增 `release` job（见下表步骤） | 复用全绿门禁，零重复命令 |
| `README.md` 文档表 | 加一行指向本文 | 可发现性；随实施一起做 |
| `docs/HANDOFF.md` 文档索引 | 加一行指向本文 | 新会话入口能找到 |

不新增 `.github/workflows/release.yml`；不新增 `scripts/` 下的打包/校验脚本。

### `release` job 步骤（伪 YAML，命令按复用来源标注）

| # | 步骤 | 关键命令 / 配置 | 复用来源 |
|---|---|---|---|
| 1 | 触发与门禁 | `needs: [rust, web, fixtures]`；`if: startsWith(github.ref, 'refs/tags/v')`；`runs-on: windows-latest` | 本文件原则 1；MSI 走 WiX，Windows runner 最稳 |
| 2 | 权限 | job 级 `permissions: contents: write`（不放全局） | 固件仓库 `build-firmware.yml` |
| 3 | 检出 + 工具链 | `actions/checkout@v4`；`dtolnay/rust-toolchain@master`（stable）；`pnpm/action-setup@v4` 11.25.0；`actions/setup-node@v4` node 24 + pnpm cache | `ci.yml` 现有版本，保持一致 |
| 4 | 解析并校验版本 | `TAG="${GITHUB_REF_NAME}"`；`VERSION="${TAG#v}"`；`BASE="${VERSION%%-*}"`；从三处文件提取版本号与 `$BASE` 比对，不一致 `::error::` 退出 | 固件仓库 `Resolve version` 步骤的 shell 模式 |
| 5 | 构建前端 | `pnpm install --frozen-lockfile && pnpm build`（`working-directory: web`） | `ci.yml` web job 原命令；让 `web/dist` 在 Rust 编译前就位 |
| 6 | 打包 | `cd crates/nut108-app` → `node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci -f tauri,custom-protocol` | `release-notes-0.3.0.md §10` 已验证命令 |
| 7 | 收集产物 + 生成 Release Notes | MSI → `out/NUT108 Driver_${VERSION}_x64_en-US.msi`；便携 exe（`target/release/nut108-app.exe`）→ `out/nut108-app_${VERSION}_x64.exe`；写 `out/RELEASE_NOTES.md`（摘要 + `docs/release-notes-${BASE}.md` 的 commit 固定链接 + 校验提示）；`(cd out && sha256sum *.msi *.exe > SHA256SUMS.txt)` 避免把 notes 自己算进哈希；紧接着 `(cd out && sha256sum -c SHA256SUMS.txt)` 自校验，哈希写错或产物缺失当场失败，不等到人工验收 | 产物命名与 SHA 约定见 `release-notes-0.3.0.md §2`；自校验做法见 `ysu_net` 开源项目 |
| 8 | 上传 | `actions/upload-artifact@v4`，`name: driver-v${{ env.VERSION }}`，`path: out/*`，`if: always()` | 固件仓库 artifact 步骤 |
| 9a | 拒绝重复 tag | `gh release view "$GITHUB_REF_NAME" -R "$GITHUB_REPOSITORY"` 存在即 `::error::` 退出 | 保留 `gh release create`「重复即失败」口径；action-gh-release 默认会更新已有 release，见 §6 |
| 9 | 发布 | `softprops/action-gh-release@v3`：`tag_name: ${{ github.ref_name }}`、`name: NUT108 Driver ${{ github.ref_name }}`、`body_path: out/RELEASE_NOTES.md`、`prerelease: ${{ contains(github.ref_name, '-') }}`、`working_directory: out`、`files: *.msi / *.exe / SHA256SUMS.txt`、`fail_on_unmatched_files: true` | v3 当前 3.0.5，Node 24，与 ci.yml 的 node 24 一致；替代固件仓库的 `gh release create` 判定逻辑 |

### 三个需要显式处理的细节

- **tag 必须指向当前发布源码**：现有 `v0.3.0` 指向 `316bc62`，而 HEAD 已到 `2d7b1a7`。发版前用新 tag（如 `v0.3.1-rc1`）从最新 main 打，不要复用旧 tag；CI 不负责移动 tag。
- **重打不自动覆盖 Release**：`action-gh-release` 对已存在的 tag 是**更新 assets**（默认 `overwrite_files: true`），与 `gh release create` 的「重复即失败」不同。步骤 9a 的前置 `gh release view` 检查不可省。重打仍走人工：删除旧 Release / 手动补传产物，并在 `release-notes-*` 里留记录（口径同 `§7–§10`）。
- **`custom-protocol` 不能省**：只开 `tauri` 时 `tauri::is_dev()` 恒为 true，产物约 13 MB 且连 `localhost:1420` 白屏；`ci.yml` 的 `cargo check --release ... tauri,custom-protocol` 已在门禁里挡了一层，打包命令再挡一层。内嵌校验方法：在便携 exe 里搜本次 `web/dist` 的资源名（见 `release-notes-0.3.0.md §10`）。

## 4. 分阶段实施与验收

| 阶段 | 内容 | 验收标准 |
|---|---|---|
| **P0 · 门禁不动，先接构建** | `on.push.tags` + `release` job 步骤 1–8；**先不启用发布步骤** | 推测试 tag `v0.3.1-rc1`：三个门禁 job 全绿；artifact 里有 MSI、便携 exe、`SHA256SUMS.txt`；`sha256sum -c` 全 OK；便携 exe 体积约 26 MB（不是 13 MB 白屏版） |
| **P1 · 启用发布** | 打开步骤 9a + 9，接 Release Notes | 测试 tag 生成 prerelease；无后缀 tag 生成正式 release；Release 里三个产物齐全（MSI / 便携 exe / `SHA256SUMS.txt`，`sha256sum -c` 全 OK）；页面说明指向正确的 `release-notes-*.md`；重复推同一 tag 在步骤 9a 失败且不覆盖 |
| **P2 · 可选，不阻断** | ① `tools/ui/ui-smoke.mjs` 进 CI：起 `pnpm dev` + headless Chrome（CDP 9224）后跑 59 项，先设为 `continue-on-error`；稳定后再转必需。② 若构建耗时成为瓶颈，再考虑把 `web/dist` 由 web job 上传 artifact 供 rust/release 下载（当前 rust job 自行 build，保持独立，不动它）。③ 若需更结构化的变更日志，可引入 `git-cliff` 生成 `RELEASE_NOTES.md`（见 §6） | 冒烟 59/59 通过且日志留档；任何一次 dist 传递改动后 `custom-protocol` 门禁仍绿 |

**明确不进 CI 的验收项**（继续走 `docs/verification-runbook.md` 人工流程）：真机键位/RGB/DFU、GUI 点击写入、托盘退出看门狗、WebGL 上下文丢失、干净 Windows 安装卸载、30 分钟律动门禁。

## 5. 已知坑与对策

| 坑 | 来源 | 对策 |
|---|---|---|
| `generate_context!` 编译期要 `web/dist`，缺了直接失败 | `ci.yml` 注释、`HANDOFF.md` | release job 在 Rust 编译前先 `pnpm build` |
| `beforeBuildCommand` 的工作目录是 `crates/`，不是仓库根也不是 tauri 目录 | `HANDOFF.md` | 保持 `pnpm --dir ../web build` 原样；本机 `--config` 覆盖是 shim 临时方案，CI 不需要 |
| 本机 `pnpm` shim 坏、Bash 每次调用丢后台服务 | 用户环境记录 | CI 用 `pnpm/action-setup`；本地验证仍按 `verification-runbook.md` 起停同调用 |
| MSI 的 SHA256 每次打包都变（WiX 写时间戳） | `release-notes-0.3.0.md §3` | 只以当次 `SHA256SUMS.txt` 为准，不在文档里固化哈希 |
| `commands.rs` 整模块 `#[cfg(feature = "tauri")]` 门控，默认 workspace 命令不编译它 | `README.md`、`HANDOFF.md` | 门禁里的 `--features tauri` / `--features tauri,custom-protocol` 两项不能删 |
| tag 版本与源码版本漂移 | 固件仓库同款问题 | CI 校验三处文件；预发行后缀只出现在 tag；不用会自动推导 tag 的 action |
| `gh release create` 无 `contents: write` 会 403 | 固件仓库 workflow | 权限放 job 级，不放全局 |
| `action-gh-release` 会更新已有 Release 而不是失败 | `softprops/action-gh-release@v3` README | 步骤 9a 前置 `gh release view`；`fail_on_unmatched_files: true` 防产物缺失静默发布 |
| GitHub 可能规范化资源名中的特殊字符 | `softprops/action-gh-release@v3` README | 产物名沿用已验证命名；发布后人工核对 Release 页面的文件名与 `SHA256SUMS.txt` 一致 |
| 打包版 GUI 的 WebView2 / 3D 需要在真实桌面验证 | `HANDOFF.md` | 出包后由烈酒双击复验，CI 不模拟 |

## 6. 开源方案评估（2026-12-05）

结论：**骨架保留，仅替换发布步骤；`tauri-action` 判定为负收益。**

| 方案 | 覆盖计划步骤 | 适配性 | 结论 |
|---|---|---|---|
| 手写 `gh release create`（固件仓库口径） | 9 | 零依赖、口径可控，但无上传重试、错误诊断弱 | 基线，被替换 |
| `softprops/action-gh-release@v3`（3.0.5） | 9（顺带 8） | Node 24 与 ci.yml 一致；glob assets / `fail_on_unmatched_files` / `body_path` / 并发与小校验和文件修复 | **采用**，替换步骤 9 |
| `tauri-apps/tauri-action@v1` | 6→9 全包 | 四个硬伤见下 | 不采用 |
| `release-please` / `semantic-release` / `changesets` | 版本 bump + changelog | 与原则 5「手动打 tag、不自动改版本号」冲突，且管不了三处版本文件 | 不采用 |
| `git-cliff` | Release Notes 生成 | 计划 NOTES 指向已有 `release-notes-*.md`，收益低 | P2 可选 |
| `cargo-dist` | Rust 产物全家桶 | 面向 CLI binary，Tauri GUI + MSI + 便携 exe 适配成本高于收益 | 不采用 |

### `tauri-action` 不采用的四个理由

1. **绕开版本校验**：从 `tauri.conf.json` 读版本、`tagName: v__VERSION__` 自动推 tag，使步骤 4 的三处一致性校验失去意义。
2. **便携 exe 拿不到**：`uploadPlainBinary` 官方限定只能配 `--no-bundle` 用，与 MSI 同时产出冲突；`SHA256SUMS.txt` 也不覆盖，两步仍得自写。
3. **项目布局非标准**：`tauri.conf.json` 在 `crates/nut108-app`、CLI 在 `web/node_modules`，需同时配 `projectPath` 和 `tauriScript`（CLI 路径不能含空格），比现有 `node ../../web/node_modules/@tauri-apps/cli/tauri.js build` 更长。
4. **绑死 build + release**：要么与门禁重复构建，要么破坏 `needs: [rust, web, fixtures]` 的单门禁源原则。

其真正价值在 updater（`uploadUpdaterJson` + 签名）；计划已排除自动更新，将来开再做。

### 行为差异（实施时必须保留）

`gh release create` 遇已有 tag 失败；`action-gh-release` 默认更新已有 Release 的 assets。步骤 9a 的前置 `gh release view` 检查不可省，否则 P1「重复推 tag 失败且不覆盖」验收不成立。

### 真实开源项目的实践佐证（2026-12-05 复核）

- **`cinnyapp/cinny-desktop`**：`tauri-action` **只用来 build**（不传 `tagName` / `releaseName`，因此不建 Release），再用 `softprops/action-gh-release@v3` 上传打包产物。与本方案「保留自己的 build 命令、只换发布步骤」的组合思路一致；它把 action 固定到 commit SHA（`v3.0.4`），比浮动 `@v3` 更抗供应链漂移，可作后续硬化项。
- **`wide-sky-with-me/ysu_net`**：发布前跑 `sha256sum -c SHA256SUMS` 自校验；发布用 `gh release create --verify-tag --notes-file ... --latest=false`。`--verify-tag` 保证 tag 与当前 commit 对应，`--latest=false` 防预发行占「Latest」位——本方案的 tag 由 push 触发，前者天然满足；后者 GitHub 对 prerelease 本就不设 latest，无需额外配置。
- **`tcnksm/ghr`**（Go，MIT）：`ghr -soft TAG out/` 的 `-soft` 语义正是「tag 已存在则拒绝」，可一步替代步骤 9a；但为一个 flag 引入外部二进制不划算，保留现有 `gh release view` 检查。
- **`monkescience/yeet`** / **`JReleaser`**：前者从 conventional commits 自动开 release PR 并打 tag，后者统管校验和/签名/发布/公告——能力都超出本案，且与原则 5「手动打 tag、不自动改版本号」冲突，不采用。

## 7. 参考资料

- 门禁现状与已踩坑：`.github/workflows/ci.yml`、`docs/HANDOFF.md`（§坑清单）
- 发布骨架：`../nut108-signalrgb/.github/workflows/build-firmware.yml`
- 打包与产物事实：`docs/releases/release-notes-0.3.0.md`
- 人工验收：`docs/verification-runbook.md`
- 门禁命令条目：`docs/plans/plan.md §5.1 / §10`、`README.md` 本地构建段
- 发布 action 行为：`softprops/action-gh-release@v3` README（inputs、重复 tag / 资产更新行为）
- 方案评估：`tauri-apps/tauri-action@v1` README / `action.yml`（`uploadPlainBinary`、`projectPath`、`tauriScript` 约束）
- 真实项目对照：`cinnyapp/cinny-desktop/.github/workflows/tauri2.yml`（tauri-action 只 build + action-gh-release 上传）、`wide-sky-with-me/ysu_net/.github/workflows/tauri.yml`（发布前 `sha256sum -c`、`--verify-tag`）

## 8. 实施记录（2026-12-05）

P0 + P1 已落地，差异只有一处有意偏离伪 YAML：MSI 产物名用 `BASE`（tag 的基准版本），便携 exe 用完整 `VERSION`（含 `-rcN`）。这样 MSI 文件名始终等于 MSI 内部版本，预发行只在 exe 名与 Release 名出现。

| 项 | 实施结果 |
|---|---|
| 触发与门禁 | `ci.yml` 的 `on.push.tags: ['v*']` + `release` job `needs: [rust, web, fixtures]` |
| 版本锚点 | 三处版本从 `0.3.0` 升到 `0.3.1`，`Cargo.lock` 同步；测试 tag `v0.3.1-rc1` 的 base `0.3.1` 与三处一致 |
| 版本校验 | 从 `Cargo.toml` 的 `[workspace.package]`、`tauri.conf.json`、`web/package.json` 提取，任一不等即 `::error::` 退出 |
| 构建 | `pnpm install --frozen-lockfile && pnpm build` → `tauri.js build --bundles msi --ci -f tauri,custom-protocol` |
| 产物 | `out/NUT108 Driver_0.3.1_x64_en-US.msi`、`out/nut108-app_0.3.1-rc1_x64.exe`、`out/RELEASE_NOTES.md`、`out/SHA256SUMS.txt` |
| 校验和 | `sha256sum` 生成后立刻 `sha256sum -c`，两项 OK 才继续；artifact `driver-v${{ env.VERSION }}` 用 `if: always()` 上传 |
| 发布 | 先 `gh release view` 拒绝重复 tag，再用 `softprops/action-gh-release@v3` 上传；`prerelease` 由 tag 是否带 `-` 决定；`body_path` 用 `${{ github.workspace }}/out/RELEASE_NOTES.md`（action 从进程 cwd 解析该路径，不受 `working_directory` 影响） |
| 文档 | 新增 `docs/releases/release-notes-0.3.1.md`；`README.md` 与 `docs/HANDOFF.md` 文档索引补两行 |

### 验收结果（2026-12-05）

| 验收项 | 结果 |
|---|---|
| CI run | [`47515361374`](https://github.com/lie-jiu/nut108-driver/actions/runs/47515361374)（`v0.3.1-rc1`，commit `856ee22`）**success**；`rust (stable)` / `rust (1.92.0)` / `web` / `fixtures` / `release` 全绿 |
| workflow artifact | `driver-v0.3.1-rc1`，35,899,648 B，未过期 |
| prerelease | [v0.3.1-rc1](https://github.com/lie-jiu/nut108-driver/releases/tag/v0.3.1-rc1) 已创建，`prerelease: true`；Release Notes 正确指向 commit 固定的 `docs/releases/release-notes-0.3.1.md` |
| Release assets | MSI 18,141,184 B、便携 exe 26,791,424 B、`SHA256SUMS.txt` 195 B；`fail_on_unmatched_files: true` 未触发。exe 约 25.54 MiB，不是 13 MB 白屏版 |
| 哈希自校验 | CI 步骤 `收集产物、生成说明并校验 SHA256` 的 `sha256sum -c` 两项 OK；发布页 `SHA256SUMS.txt`：MSI `09633d04ba1617e774b1bb8383c7a9bdcb53790d8dd4389a1afa59738cb22f49`、exe `30fcf6588e8dd3ef50cf5791287eaaf25c71d89c3e573f2af92b4b032b245df8` |
| 资源名规范化 | GitHub 把 MSI 资产名改成 `NUT108.Driver_0.3.1_x64_en-US.msi`，action 用 `label` 恢复了 `NUT108 Driver_0.3.1_x64_en-US.msi`；与计划 §5 的预期一致 |

本地代理阻断 `objects.githubusercontent.com`，未在本机二次下载二进制复算哈希；以上以 CI 内 `sha256sum -c`、Release API 资产元数据与发布页校验和文本为准。GUI 双击、MSI 安装/卸载与真机验证仍按计划不进 CI。
