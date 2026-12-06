#!/usr/bin/env node
/**
 * 一条命令重建中文字体子集：
 *   1. `extract-font-chars.mjs` 从静态 UI 文案抽出字符清单；
 *   2. `subset_font.py` 把源字体裁到这份清单、只留 400 / 500 两档。
 *
 * Python 由 fontTools + brotli 驱动；Windows 上常见多个 python 互不相同，
 * 这里按 PYTHON 环境变量 → python3 → python → py 的顺序探测，谁 import 得通就用谁。
 */
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WEB = path.resolve(HERE, "..");

function run(command, args, label) {
  const result = spawnSync(command, args, { cwd: WEB, stdio: "inherit" });
  if (result.error) {
    return { ok: false, reason: result.error.message };
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
  if (label) {
    console.log(`✓ ${label}`);
  }
  return { ok: true };
}

const extract = run(process.execPath, [path.join(HERE, "extract-font-chars.mjs")]);
if (!extract.ok) {
  process.exit(1);
}

// Windows 常同时装着好几个 python，默认那个通常没有 fontTools —— 逐个试，谁 import 得通用谁。
const candidates = [
  process.env.PYTHON,
  process.platform === "win32"
    ? path.join(WEB, ".venv", "Scripts", "python.exe")
    : path.join(WEB, ".venv", "bin", "python"),
  "python3",
  "python",
  "py",
].filter(Boolean);

const probed = [];
let interpreter = null;
for (const candidate of candidates) {
  const probe = spawnSync(candidate, ["-c", "import fontTools, brotli"], { stdio: "ignore" });
  probed.push(`${candidate} (${probe.status === 0 ? "可用" : "缺 fontTools"})`);
  if (probe.status === 0) {
    interpreter = candidate;
    break;
  }
}

if (!interpreter) {
  console.error(
    "\n找不到带 fontTools + brotli 的 Python，字体子集没有重建。\n" +
      `已尝试：\n  ${probed.join("\n  ")}\n\n` +
      "修法（任选其一）：\n" +
      "  1. 给任意一个解释器装上依赖：python -m pip install fonttools brotli\n" +
      "  2. 指定解释器：PYTHON=/path/to/python node scripts/build-font-subset.mjs\n" +
      "  3. 建项目虚拟环境：python -m venv .venv && .venv/Scripts/pip install fonttools brotli",
  );
  process.exit(1);
}

console.log(`使用解释器：${interpreter}`);
run(interpreter, [path.join(HERE, "subset_font.py"), ...process.argv.slice(2)]);
