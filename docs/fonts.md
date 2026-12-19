# 中文字体子集化

> 2026-12-06 落地。中文不再打包完整 Noto Sans SC，而是按「静态 UI 文案里真正出现的字符」裁剪，
> 只留 400 / 500 两档字重，字集外一律回退系统 `Microsoft YaHei UI`。

## 0. 结论

| | 改动前 | 改动后 |
|---|---|---|
| 中文（`@fontsource/noto-sans-sc` 400/500） | **10.5 MB** / 392 个 woff+woff2 分片 | **171.8 KB** / 2 个 woff2 |
| 拉丁（Fira Sans / Fira Code） | 1.0 MB / 68 文件（400/500/600，含 cyrillic、greek、symbols2） | 145.0 KB / 6 文件（只有 latin，只有 400/500） |
| `web/dist` 全量 | 17 MB | 3.6 MB |

字体子集的两个指标（以当前 `web/src/fonts/static-glyphs.json` 为准）：字符 **783** 个（**664 汉字** + 24 标点/符号 + 95 ASCII）；693 / 582 是 2026-12-06 初次落地时的快照。

## 1. 字集怎么来的：只收静态文案

抽取脚本 `web/scripts/extract-font-chars.mjs`（产物 `web/src/fonts/static-glyphs.txt`）。

| 收 | 依据 |
|---|---|
| JSX 文本节点 `〈div〉重置〈/div〉` | 直接渲染 |
| JSX 属性里的字符串 `title="删除"` / `aria-label={"第 3 层"}` | 直接渲染 |
| 代码里的字符串字面量（常量表、`const label = "宏"`、模式名数组） | 多数是 UI 文案 |
| `web/index.html` 的中文（`<title>`） | 窗口标题 |
| ASCII `0x20–0x7E` 整段 | 数字、`±` 之外的符号、英文；价格远小于 CJK 单字，全收省心 |

| 不收 | 原因 |
|---|---|
| 注释、JSDoc | 永不渲染；正则扫全文时它们曾贡献 60% 的字形 |
| `console.*(...)` / `new XxxError(...)` 的实参（3 处） | 只进控制台 |
| `${}` 模板插值表达式 | 文案运行时拼接，字形不可静态推导 |
| `*.test.*`、`api/mock.ts`、`fixtures/**/*.json` | 测试与运行时数据，不属于静态 UI |
| 未出现的汉字/标点 | 目标就是「不收录未使用字形」 |

后果是明确接受的：mock 设备名、用户自己起的方案名、键码目录里的中文名这类**运行时数据**，
会逐字回退到雅黑渲染，视觉上只是那一两个字的字面不同，不会出豆腐块。

## 2. 生成流程

```bash
cd web
pnpm font:build      # = 抽取字符 → 裁剪字体；等价于下面两步
pnpm font:chars      # 只重算字符清单（不需要 Python）
node scripts/build-font-subset.mjs   # 同上，需要 Python：pip install fonttools brotli
```

- 源字体：`google/fonts` 仓库的 `NotoSansSC[wght].ttf`（OFL-1.1，wght 100–900）。
  首次运行自动下载到 `web/.cache/fonts/`（16.9 MB，已 gitignore），之后离线可用；
  也可 `--source <path>` 指定本地 ttf。
  **不要**退回用 `@fontsource/noto-sans-sc` 的单档文件：那 8248 字形连 `→` 都没有
  （`DockProfiles` 的应用顺序文案里有），会逼出跨字体拼接。
- `scripts/subset_font.py` 对每个字重先 `instantiateVariableFont(font, {"wght": w})`
  得到静态轮廓（丢 fvar/gvar），再 `pyftsubset` 裁字形：
  保留 `ccmp,locl,mark,mkmk,kern,liga,clig,calt,palt,halt` 排版特性，
  丢 `BASE,vhea,vmtx,STAT,DSIG`（纯横排界面用不到）。
- 产物 family 名改为 **`Noto Sans SC Subset`**，避免与机器上安装的完整版 Noto Sans SC 混名。

Windows 上常见多个 `python` 且只有其中一个带 fontTools，包装脚本会依次探测
`PYTHON` → `.venv/Scripts/python.exe` → `python3` → `python` → `py`，
并在全部失败时打印已尝试的解释器。本机可用：

```bash
PYTHON=/c/Users/liejiu/.workbuddy/binaries/python/envs/default/Scripts/python.exe pnpm font:build
```

## 3. 落盘文件与配置

| 文件 | 作用 |
|---|---|
| `web/src/fonts/noto-sans-sc-subset-400.woff2` | 子集产物（85.5 KB），入库 |
| `web/src/fonts/noto-sans-sc-subset-500.woff2` | 子集产物（86.3 KB），入库 |
| `web/src/fonts/static-glyphs.txt` | 字符清单，`pyftsubset --text-file` 的输入，入库 |
| `web/src/fonts/static-glyphs.json` | 审计报告（字数分类、来源统计），入库 |
| `web/scripts/extract-font-chars.mjs` | 字符抽取（无依赖状态机，不引 TS 编译器） |
| `web/scripts/subset_font.py` | 实例化 + 裁剪 |
| `web/scripts/build-font-subset.mjs` | 一条命令串起两步 + Python 探测 |
| `tools/ui/font-coverage.mjs` | 构建后真机 UI 覆盖率校验（见 §5） |
| `web/.cache/fonts/` | 源字体缓存，**不入库** |

`web/src/styles/fonts.css`（新增，被 `main.tsx` 引入）：

```css
@font-face {
  font-family: "Noto Sans SC Subset";
  font-style: normal;
  font-weight: 400;
  font-display: swap;
  src: url("../fonts/noto-sans-sc-subset-400.woff2") format("woff2");
}
@font-face {
  font-family: "Noto Sans SC Subset";
  font-style: normal;
  font-weight: 500;
  font-display: swap;
  src: url("../fonts/noto-sans-sc-subset-500.woff2") format("woff2");
}
```

`web/src/styles/tokens.css` 的字体栈（`--font-brand` / `--font-code` 同理）：

```css
--font-body:
  "Fira Sans", "Noto Sans SC Subset", "Noto Sans SC", "Microsoft YaHei UI",
  "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
```

顺序含义：拉丁先给 Fira Sans；中文给子集；`Noto Sans SC` 让装了完整版的机器自己补；
**`Microsoft YaHei UI` 是子集缺字的第一兜底**，后面才是系统 UI 字体。

`web/src/main.tsx`：删掉 `@fontsource/noto-sans-sc/{400,500}.css`，改为 `import "./styles/fonts.css"`；
Fira 从 `400.css` 换成 `latin-400.css` 并**去掉 600**（只此一套字母，不再带 cyrillic/greek/symbols2）。
`web/package.json` 移除 `@fontsource/noto-sans-sc`（连 `pnpm-lock.yaml` 的依赖条目一起去掉，
CI 的 `--frozen-lockfile` 仍成立），并新增 `font:chars` / `font:build` 两个脚本。

## 4. 字重约定

全站只有两档字重，`font-synthesis: none` 保证不会合成假粗体：

| 字面 | 来源 | 用在哪 |
|---|---|---|
| 400 | 子集 400 + Fira Sans 400 | 正文默认 |
| 500（`font-medium`） | 子集 500 + Fira Sans 500 / Fira Code 500 | 按钮、品牌「N」方块、「NUT108」字样 |

原先 `font-semibold`（600）只用在这两处品牌标识上，为落实「只保留 400/500」已改为
`font-medium`，`@fontsource/*/latin-600.css` 一并去掉（省 80 KB）。视觉上品牌字样由 600 降到 500，
字形本身不变；要恢复就把这两处类名和 600 的 css 一起加回来。

三档及以上（700/800/900）从未引入，`--font-body` / `--font-brand` / `--font-code` 三个栈共用这两档。
将来若要中文 600（例如标题加粗），必须同时改 `WEIGHTS` 表、`fonts.css` 与本节，再重跑 `pnpm font:build`。

## 5. 验证

1. **字形级**：`subset_font.py` 每次生成后回读 cmap，断言字符清单全部命中
   （初次构建：693 字符 / 716 字形，`400: 85.5 KB`、`500: 86.3 KB`；当前字符清单 783，产物是否同步以仓库 woff2 为准）。
   **当前提示**：`static-glyphs.txt` 已到 783 字符（含「贪 / 吃 / 蛇」）。若本机没有 fontTools，
   `web/src/fonts/*.woff2` 就无法重跑 `pnpm font:build`——在补跑之前，新增字会回退到系统字体
   （Windows 雅黑 / Linux Noto Sans CJK），不会出现豆腐块；是否已重跑以仓库里的 woff2 产物为准。
2. **界面级**：`tools/ui/font-coverage.mjs` 起 `vite preview` + headless Chrome，
   遍历 9 个模式与设置抽屉各页，收集 `document.body.innerText`，
   把每个字分成「子集命中 / 运行时数据 / 意外缺失」三类，有第三类即退出码 1。

```bash
cd web && ./node_modules/.bin/vite preview --port 4173 &
"/c/Program Files/Google/Chrome/Application/chrome.exe" --headless=new --disable-gpu \
  --remote-debugging-port=9225 --window-size=1440,920 about:blank &
SMOKE_BASE_URL=http://127.0.0.1:4173 node ../tools/ui/font-coverage.mjs 9225
```

2026-12-06 实跑结果：

```
已加载字体面：400:loaded,500:loaded
body font-family："Fira Sans", "Noto Sans SC Subset", "Noto Sans SC", "Microsoft YaHei UI", ...
DOM 文本去重字符 454 个；子集未覆盖 2 个
  回退渲染（预期来自 mock/运行时数据）：浏×14 器×14
  ✓ 静态文案 100% 命中子集，未覆盖的字全部来自运行时数据
```

「浏 / 器」来自顶栏的 mock 徽章「浏览器预览」，属于运行时数据，走雅黑回退。

## 6. 维护须知

- **改文案后必须重建**：新增的汉字不会被自动收录，`pnpm font:build` 后在 `git diff` 里应能看到
  `static-glyphs.txt` 与两个 woff2 变体；漏了不会崩，但那个字会退回雅黑。
  建议把 `pnpm font:build` 当成与「改图标」同级的动作，提交前跑一次覆盖率脚本。
- 构建不依赖 Python：woff2 已入库，`pnpm build` 只做 Vite 打包；CI 不跑字体生成。
- 拉丁只留 latin 切片是有意取舍：界面是 zh-CN，cyrillic/greek/latin-ext 用不到；
  将来若真出现这些文字，会落到 `Microsoft YaHei UI`。
- 遗留小项：`@fontsource` 的 css 同时声明 `woff` 与 `woff2`，Vite 会把两份都打进 dist
  （6 个文件里 3 个是多余的 woff，约 74 KB）。要消掉得自写 `@font-face` 指向
  `node_modules/@fontsource/*/files/*.woff2`，收益不大，暂不做。
