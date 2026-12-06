#!/usr/bin/env node
/**
 * 从静态 UI 源码抽取「字体子集需要覆盖的字符」。
 *
 * 为什么不用正则扫全文：正则会把中文注释、JSDoc、测试描述一起扫进去 ——
 * 那样字体里会混进大量永远不会渲染的字形，与「只收录实际文案」的目标相反。
 *
 * 这里用无依赖的字符状态机，把源码切成三类片段：
 *   - 注释（`//` / 带 * 的块注释）：丢弃；
 *   - 字符串 / 模板字符串：取内容（JSX 属性值、常量表、Select 选项等）；
 *   - 其余代码区：只取其中的非 ASCII 字符 —— TSX 里的 JSX 文本节点天然落在这里，
 *     而代码标识符本身是 ASCII，不会污染字集。
 *
 * 刻意排除的（运行时拼接 / 非 UI）：
 *   - `console.*(...)` 与 `new XxxError(...)` 的实参（先整体遮掉再扫描）；
 *   - 带 `${}` 的模板插值表达式本身（只取模板里的静态片段）；
 *   - 测试文件、`api/mock.ts`（模拟数据属于运行时数据，不属于静态文案）；
 *   - 注释。
 *
 * 输出：
 *   web/src/fonts/static-glyphs.txt   给 pyftsubset 的 --text-file
 *   web/src/fonts/static-glyphs.json  审计用：字符表 + 来源统计
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WEB = path.resolve(HERE, "..");
const SRC = path.join(WEB, "src");
const OUT_DIR = path.join(SRC, "fonts");
const OUT_TXT = path.join(OUT_DIR, "static-glyphs.txt");
const OUT_JSON = path.join(OUT_DIR, "static-glyphs.json");

const ASCII_MIN = 0x20;
const ASCII_MAX = 0x7e;

const SKIP_FILE = [/\.(test|spec)\.(ts|tsx)$/, /\.d\.ts$/];
/** 模拟数据里的中文是「数据」不是「静态文案」，不进子集。 */
const SKIP_PATH = ["src/api/mock.ts"];

const isNonAscii = (ch) => ch.codePointAt(0) > ASCII_MAX;

function walk(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full, out);
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

/**
 * 把 `console.xxx(...)` / `new XxxError(...)` 的实参整体替换成空格。
 * 只做等长替换，保证后续扫描的偏移不变；括号配对按「跳过字符串字面量」处理。
 */
function maskNonUiCalls(text) {
  const pattern = /(?:console\s*\.\s*\w+\s*\(|new\s+\w*Error\s*\()/g;
  let out = text;
  for (const match of text.matchAll(pattern)) {
    let depth = 1;
    let i = match.index + match[0].length;
    while (i < text.length && depth > 0) {
      const ch = text[i];
      if (ch === '"' || ch === "'" || ch === "`") {
        const quote = ch;
        i += 1;
        while (i < text.length && text[i] !== quote) {
          if (text[i] === "\\") {
            i += 1;
          }
          i += 1;
        }
      } else if (ch === "(") {
        depth += 1;
      } else if (ch === ")") {
        depth -= 1;
      }
      i += 1;
    }
    const end = Math.min(i, text.length);
    out = out.slice(0, match.index) + " ".repeat(end - match.index) + out.slice(end);
  }
  return out;
}

/**
 * 切分源码。返回 `{ code, strings }`：
 * `code` 是注释/字符串之外的所有字符，`strings` 是每个字符串字面量的内容。
 */
function scanSource(source) {
  const code = [];
  const strings = [];
  let i = 0;
  let text = "";

  const flushText = () => {
    if (text) {
      strings.push(text);
      text = "";
    }
  };

  while (i < source.length) {
    const ch = source[i];
    const next = source[i + 1];

    if (ch === "/" && next === "/") {
      while (i < source.length && source[i] !== "\n") {
        i += 1;
      }
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < source.length && !(source[i] === "*" && source[i + 1] === "/")) {
        i += 1;
      }
      i += 2;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i += 1;
      while (i < source.length && source[i] !== quote) {
        if (source[i] === "\\") {
          i += 1;
        }
        if (i < source.length) {
          text += source[i];
        }
        i += 1;
      }
      i += 1;
      flushText();
      continue;
    }
    if (ch === "`") {
      i += 1;
      while (i < source.length && source[i] !== "`") {
        if (source[i] === "\\") {
          code.push(source[i]);
          i += 1;
          if (i < source.length) {
            code.push(source[i]);
          }
          i += 1;
          continue;
        }
        if (source[i] === "$" && source[i + 1] === "{") {
          // 插值表达式是运行时拼出来的，只保留花括号本身，不采集内容。
          let depth = 1;
          i += 2;
          while (i < source.length && depth > 0) {
            if (source[i] === "{") {
              depth += 1;
            } else if (source[i] === "}") {
              depth -= 1;
            }
            i += 1;
          }
          continue;
        }
        text += source[i];
        i += 1;
      }
      i += 1;
      flushText();
      continue;
    }

    code.push(ch);
    i += 1;
  }
  flushText();
  return { code: code.join(""), strings };
}

function sortChars(list) {
  return [...list].sort((a, b) => a.codePointAt(0) - b.codePointAt(0));
}

const HANZI_RE = /[\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff]/;

const files = walk(SRC).filter((file) => {
  const rel = path.relative(WEB, file).replace(/\\/g, "/");
  return !SKIP_FILE.some((re) => re.test(rel)) && !SKIP_PATH.includes(rel);
});

const fromStrings = new Set();
const fromCode = new Set();
let maskedCallCount = 0;

for (const file of files) {
  const raw = readFileSync(file, "utf8");
  const masked = maskNonUiCalls(raw);
  maskedCallCount += (raw.match(/(?:console\s*\.\s*\w+\s*\(|new\s+\w*Error\s*\()/g) ?? []).length;
  const { code, strings } = scanSource(masked);

  for (const ch of code) {
    if (isNonAscii(ch)) {
      fromCode.add(ch);
    }
  }
  for (const str of strings) {
    for (const ch of str) {
      if (isNonAscii(ch)) {
        fromStrings.add(ch);
      }
    }
  }
}

// index.html 的 <title> 是静态文案（窗口标题栏），HTML 里的中文也一并收进来。
const html = readFileSync(path.join(WEB, "index.html"), "utf8")
  .replace(/<!--[\s\S]*?-->/g, "")
  .replace(/<script[\s\S]*?<\/script>/g, "");
for (const ch of html) {
  if (isNonAscii(ch)) {
    fromStrings.add(ch);
  }
}

const all = new Set([...fromStrings, ...fromCode]);
const sorted = sortChars(all);
const ascii = [];
for (let code = ASCII_MIN; code <= ASCII_MAX; code += 1) {
  ascii.push(String.fromCharCode(code));
}

const hanzi = sorted.filter((ch) => HANZI_RE.test(ch));
const marks = sorted.filter((ch) => !HANZI_RE.test(ch));

mkdirSync(OUT_DIR, { recursive: true });
// pyftsubset 的 --text-file 会把内容整体当字符集，末尾不要留换行，避免额外收进 \n。
writeFileSync(OUT_TXT, ascii.join("") + sorted.join(""), "utf8");

const report = {
  generator: "web/scripts/extract-font-chars.mjs",
  scannedFiles: files.length,
  maskedNonUiCalls: maskedCallCount,
  asciiCount: ascii.length,
  hanziCount: hanzi.length,
  markCount: marks.length,
  totalChars: ascii.length + sorted.length,
  hanzi: hanzi.join(""),
  punctuationAndSymbols: marks.join(""),
};
writeFileSync(OUT_JSON, `${JSON.stringify(report, null, 2)}\n`, "utf8");

console.log(
  `扫描 ${files.length} 个文件、遮掉 ${maskedCallCount} 处非 UI 调用 → 汉字 ${hanzi.length} + 符号 ${marks.length} + ASCII ${ascii.length} = ${report.totalChars} 个字符`,
);
console.log(`  清单：${path.relative(WEB, OUT_TXT)}`);
console.log(`  审计：${path.relative(WEB, OUT_JSON)}`);
