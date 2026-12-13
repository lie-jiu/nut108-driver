#!/usr/bin/env node
/**
 * 从 nut108-signalrgb 同步内置固件到 `firmware/`。
 *
 * 界面上的「一键更新 / 一键还原官方固件」不依赖用户机器上是否存在固件仓库：
 * 两份 bin 与清单在编译期被 `include_bytes!` 嵌进 `nut108d`。代价是版本升级
 * 必须重新同步并提交 —— 所以同步脚本要能被 CI 复算。
 *
 * **只取正式版（release）**：`-rc` 包只用于刷机验证，不进发布产物。版本检测
 * 与内置固件都以正式版为准，界面不会把 rc 当成「可更新目标」。
 *
 * 用法：
 *   node tools/firmware/sync-firmware.mjs                     # 本地仓库优先，必要时从 GitHub 正式版下载
 *   node tools/firmware/sync-firmware.mjs --repo D:/fw-repo   # 指定固件仓库
 *   node tools/firmware/sync-firmware.mjs --github            # 忽略本地 dist，强制从 GitHub 正式版取
 *   node tools/firmware/sync-firmware.mjs --update path.bin   # 手工指定更新包（文件名须带版本号）
 *   node tools/firmware/sync-firmware.mjs --check             # 只校验已提交的清单与 bin 是否一致
 *
 * 取包规则（按优先级）：
 *   1. `--update <file>`；
 *   2. 固件仓库 `dist/` 里版本最高的**正式版** bin；
 *   3. GitHub `/releases/latest`（该接口天然只返回正式版）的 bin 资产，
 *      下载后与同一 release 里的 `SHA256SUMS.txt` 对账。
 * 2、3 同时可用时取版本较高者；同版本优先 GitHub 资产（权威）。
 *
 * **两道路闸**：GitHub 资产缺 `SHA256SUMS.txt` 或缺对应条目即拒绝（不静默
 * 跳过）；落盘前还要过向量表检查——哈希自洽的 HTML 错误页在这里被识破。
 *
 * `--check` 在清单、bin 内容、哈希、向量表任一对不上时以退出码 1 结束，供 CI
 * 门禁使用；它**不联网**，也不要求本机存在固件仓库。
 */

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const outDir = join(root, "firmware");
const manifestPath = join(outDir, "manifest.json");
const REPO_SLUG = "lie-jiu/nut108-signalrgb";

const args = process.argv.slice(2);
const flag = (name, fallback = null) => {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && args[index + 1] && !args[index + 1].startsWith("--")
    ? args[index + 1]
    : fallback;
};
const checkOnly = args.includes("--check");
const forceGithub = args.includes("--github");
const repo = resolve(root, flag("repo", process.env.NUT108_FIRMWARE_REPO ?? "../nut108-signalrgb"));

/** 正式版文件名：`leku_nut108_signalrgb_v69.2.1.bin`；`-rc1` 一律排除。 */
function isStableBin(name) {
  return /^leku_nut108_signalrgb_v\d+\.\d+\.\d+\.bin$/i.test(name);
}

/** 版本串排序：先数字段，再处理 `-rcN` 这类预发行后缀（发行版 > 预发行）。 */
function compareVersion(a, b) {
  const split = (text) => {
    const [core, pre = ""] = text.split("-", 2);
    return { core: core.split(".").map((part) => Number.parseInt(part, 10) || 0), pre };
  };
  const left = split(a);
  const right = split(b);
  for (let i = 0; i < Math.max(left.core.length, right.core.length); i += 1) {
    const diff = (left.core[i] ?? 0) - (right.core[i] ?? 0);
    if (diff !== 0) {
      return diff;
    }
  }
  if (left.pre === right.pre) {
    return 0;
  }
  if (!left.pre) {
    return 1;
  }
  if (!right.pre) {
    return -1;
  }
  const number = (text) => Number.parseInt(text.replace(/\D/g, ""), 10) || 0;
  return number(left.pre) - number(right.pre);
}

function versionOf(file) {
  const stem = basename(file).replace(/\.bin$/i, "");
  const match = /v(\d+\.\d+\.\d+(?:-[A-Za-z0-9]+(?:\.[A-Za-z0-9]+)*)?)/.exec(stem);
  if (!match) {
    throw new Error(`文件名里找不到版本号：${file}`);
  }
  return match[1];
}

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

// ---- 向量表 sanity -------------------------------------------------------
// 裸 bin 没有签名，哈希只证明「文件没被改过」。一份 HTML 错误页同样能让
// 长度、哈希、清单三者自洽——只有向量表能识破它不是固件。
const SRAM_BASE = 0x20000000;
const SRAM_WINDOW = 0x00020000; // 128 KiB 粗筛窗口（WB32FQ95 实为 36 KiB）
const FLASH_BASE = 0x08000000;
const FLASH_WINDOW = 0x01000000; // 16 MiB 粗筛窗口（WB32FQ95 实为 256 KiB）

function hex32(value) {
  return `0x${value.toString(16).padStart(8, "0")}`;
}

/**
 * 返回 null 表示前 8 字节像 WB32 应用区固件，否则返回一句给人看的原因。
 * 规则与 `nut108-dfu` 的 `vector_table_problem` 保持一致。
 */
function vectorTableProblem(bytes, label) {
  if (bytes.length < 8) {
    return `${label} 只有 ${bytes.length} 字节，放不下向量表`;
  }
  const sp = bytes.readUInt32LE(0);
  const reset = bytes.readUInt32LE(4);
  if (sp < SRAM_BASE || sp > SRAM_BASE + SRAM_WINDOW) {
    return `${label} 的初始 SP ${hex32(sp)} 不落在 SRAM 窗口 ${hex32(SRAM_BASE)}..${hex32(SRAM_BASE + SRAM_WINDOW)}：这不像 WB32 固件`;
  }
  if (reset < FLASH_BASE || reset >= FLASH_BASE + FLASH_WINDOW) {
    return `${label} 的 Reset 向量 ${hex32(reset)} 不落在 flash 窗口：这不像 WB32 固件`;
  }
  if ((reset & 1) === 0) {
    return `${label} 的 Reset 向量 ${hex32(reset)} 没有 Thumb 位：这不像可执行固件`;
  }
  return null;
}

/** 拉一段文本：优先 curl（走系统代理），失败再退回 Node fetch。 */
function httpText(url, timeoutSeconds = 20) {
  try {
    return execFileSync(
      "curl",
      // -f：HTTP 4xx/5xx 直接失败，不把 JSON 错误页当正文解析。
      ["-fsSL", "--max-time", String(timeoutSeconds), "-H", "Accept: application/vnd.github+json", url],
      { encoding: "utf8", maxBuffer: 8 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] },
    );
  } catch (error) {
    const stderr = String(error.stderr ?? "").trim();
    throw new Error(`请求 ${url} 失败：${stderr || String(error.message ?? error)}`);
  }
}

/** 下载到目标路径（先落到 `.download`，成功后改名，避免半截文件被当成固件）。 */
function download(url, dest, timeoutSeconds = 60) {
  const temp = `${dest}.download`;
  try {
    // -f：404 页面不能当成固件留下来；没有它，错误页会以退出码 0 写进 temp。
    execFileSync("curl", ["-fsSL", "--max-time", String(timeoutSeconds), "-o", temp, url], {
      stdio: ["ignore", "ignore", "pipe"],
    });
    if (!existsSync(temp) || readFileSync(temp).length === 0) {
      throw new Error("下载结果为空");
    }
    renameSync(temp, dest);
  } catch (error) {
    rmSync(temp, { force: true });
    const stderr = String(error.stderr ?? "").trim();
    throw new Error(`下载 ${url} 失败：${stderr || String(error.message ?? error)}`);
  }
}

/** 本地固件仓库 `dist/` 里版本最高的正式版。 */
function pickLocalUpdate() {
  const dist = join(repo, "dist");
  if (!existsSync(dist)) {
    return null;
  }
  const candidates = readdirSync(dist)
    .filter(isStableBin)
    .map((name) => ({ name, version: versionOf(name) }))
    .sort((a, b) => compareVersion(b.version, a.version));
  if (candidates.length === 0) {
    return null;
  }
  const pick = candidates[0];
  return { version: pick.version, name: pick.name, file: join(dist, pick.name) };
}

/** GitHub 最新**正式版**（`/releases/latest` 不返回预发行版）。失败返回 null。 */
function fetchLatestStable() {
  const body = httpText(`https://api.github.com/repos/${REPO_SLUG}/releases/latest`);
  const release = JSON.parse(body);
  const tag = typeof release.tag_name === "string" ? release.tag_name : "";
  const version = tag.replace(/^v/i, "");
  if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
    throw new Error(`最新正式版 tag 不是 vX.Y.Z：${tag || "(空)"}`);
  }
  const assets = Array.isArray(release.assets) ? release.assets : [];
  const bin = assets.find((asset) => isStableBin(asset.name ?? ""));
  if (!bin) {
    throw new Error(`正式版 ${tag} 没有可用的 .bin 资产`);
  }
  const sums = assets.find((asset) => /^SHA256SUMS\.txt$/i.test(asset.name ?? ""));
  if (!sums) {
    // 没有校验清单就没法证明「下载到的就是 release 里那个 bin」。
    // 宁可退回本地正式版，也不内置一份没对过账的二进制。
    throw new Error(`正式版 ${tag} 没有 SHA256SUMS.txt 资产，无法对账，拒绝使用`);
  }
  return {
    version,
    tag,
    name: bin.name,
    binUrl: bin.browser_download_url,
    sumsUrl: sums.browser_download_url,
  };
}

/**
 * 与 release 里的 `SHA256SUMS.txt` 强制对账。
 *
 * 缺清单、缺条目、条目哈希不是 64 位十六进制、哈希不符——一律抛错。
 * 早期版本在这些情况下静默跳过，于是「curl 拿到错误页 → 哈希自洽 → 内置成
 * update.bin」可以一路通过 `--check`，靠的就是这里的沉默。
 */
function crossCheckRemoteSums(sumsUrl, fileName, expected) {
  if (!sumsUrl) {
    throw new Error(`正式版没有 SHA256SUMS.txt，拒绝使用未经对账的 ${fileName}`);
  }
  const line = httpText(sumsUrl, 20)
    .split(/\r?\n/)
    .map((row) => row.trim())
    .find((row) => row.toLowerCase().endsWith(fileName.toLowerCase()));
  if (!line) {
    throw new Error(`SHA256SUMS.txt 里没有 ${fileName} 的记录，拒绝使用（资产可能残缺或伪造）`);
  }
  const listed = line.split(/\s+/)[0].toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(listed)) {
    throw new Error(`SHA256SUMS.txt 里 ${fileName} 的哈希不是 64 位十六进制：${listed}`);
  }
  if (listed !== expected.toLowerCase()) {
    throw new Error(
      `SHA256SUMS.txt 与固件不一致：${fileName}\n  清单 ${listed}\n  实测 ${expected}`,
    );
  }
}

/** 本地仓库里的原厂固件（厂商没有发布渠道，只能从源码树取）。 */
function stockInfo() {
  const file = join(repo, "firmware", "stock", "leku_nut108_stock.bin");
  if (!existsSync(file)) {
    throw new Error(
      `固件仓库里没有原厂固件：${file}\n（用 --repo 指向 nut108-signalrgb，或手工放置 firmware/stock.bin）`,
    );
  }
  return { file, size: readFileSync(file).length, sha256: sha256(file) };
}

function buildManifest(update, stock) {
  return {
    schema: "nut108.firmware-catalog/1",
    source: "nut108-signalrgb",
    channel: "stable",
    generated_by: "tools/firmware/sync-firmware.mjs",
    generated_at: new Date().toISOString(),
    entries: [
      {
        id: "update",
        label: "SignalRGB 自定义固件",
        kind: "signalrgb",
        version: update.version,
        file: "update.bin",
        size: update.size,
        sha256: update.sha256,
        summary: "音乐律动、装饰灯、逐键上色所需的扩展通道（0x21–0x2F）。",
        source_file: update.sourceFile,
      },
      {
        id: "stock",
        label: "原厂固件",
        kind: "stock",
        version: "stock",
        file: "stock.bin",
        size: stock.size,
        sha256: stock.sha256,
        summary: "厂商闭源固件，刷回后恢复出厂行为：律动与上色层不可用。",
        source_file: "firmware/stock/leku_nut108_stock.bin",
      },
    ],
  };
}

/** `--check`：不联网，只验「清单 ↔ 已提交 bin」，再把本地仓库的正式版当参考。 */
function verifyCommitted() {
  if (!existsSync(manifestPath)) {
    throw new Error(`缺少 ${manifestPath}，先跑一次 node tools/firmware/sync-firmware.mjs`);
  }
  const committed = JSON.parse(readFileSync(manifestPath, "utf8"));
  const problems = [];
  for (const entry of committed.entries ?? []) {
    const bin = join(outDir, entry.file);
    if (!existsSync(bin)) {
      problems.push(`缺少 ${entry.file}`);
      continue;
    }
    const bytes = readFileSync(bin);
    if (bytes.length !== entry.size) {
      problems.push(`${entry.file} 大小与 manifest 不符：${bytes.length} ≠ ${entry.size}`);
    }
    const actual = sha256(bin);
    if (actual !== entry.sha256) {
      problems.push(
        `${entry.file} 哈希与 manifest 不符：${actual.slice(0, 12)}… ≠ ${entry.sha256.slice(0, 12)}…`,
      );
    }
    // 哈希自洽也可能是错误页/空壳资产：这是 CI 里唯一能拦住坏包的地方。
    const structProblem = vectorTableProblem(bytes, entry.file);
    if (structProblem) {
      problems.push(structProblem);
    }
    if (entry.id === "update" && /-rc\d*$/i.test(entry.version)) {
      problems.push(`内置固件是预发行版 ${entry.version}：发布产物只允许正式版`);
    }
  }

  const local = existsSync(join(repo, "dist")) ? pickLocalUpdate() : null;
  if (local) {
    const recorded = committed.entries.find((entry) => entry.id === "update");
    if (recorded && compareVersion(local.version, recorded.version) > 0) {
      problems.push(`本地固件仓库有更新的正式版 ${local.version}（清单是 ${recorded.version}）`);
    }
  }

  if (problems.length > 0) {
    console.error("内置固件与 manifest.json 不一致：");
    for (const problem of problems) {
      console.error(`  - ${problem}`);
    }
    console.error("跑 node tools/firmware/sync-firmware.mjs 后重新提交 firmware/");
    process.exitCode = 1;
    return;
  }
  const update = committed.entries?.find((entry) => entry.id === "update");
  console.log(
    `固件资产一致（update=${update?.version ?? "?"}，stock，渠道 ${committed.channel ?? "未标注"}）`,
  );
}

async function sync() {
  const explicit = flag("update");
  const local = explicit
    ? { version: versionOf(explicit), name: basename(explicit), file: resolve(root, explicit) }
    : forceGithub
      ? null
      : pickLocalUpdate();

  let remote = null;
  let githubProblem = null;
  if (!explicit) {
    try {
      remote = fetchLatestStable();
    } catch (error) {
      githubProblem = String(error.message ?? error);
      console.warn(`跳过 GitHub：${githubProblem}`);
    }
  }

  let chosen;
  if (explicit) {
    chosen = { kind: "file", ...local, sourceFile: local.name };
  } else if (local && remote) {
    chosen =
      compareVersion(remote.version, local.version) > 0
        ? { kind: "remote", ...remote, sourceFile: `${remote.tag}/${remote.name}` }
        : { kind: "local", ...local, sourceFile: `dist/${local.name}` };
  } else if (remote) {
    chosen = { kind: "remote", ...remote, sourceFile: `${remote.tag}/${remote.name}` };
  } else if (local) {
    chosen = { kind: "local", ...local, sourceFile: `dist/${local.name}` };
  } else {
    throw new Error(
      "既没有本地正式版、也没有可用的 GitHub 正式版。" +
        (githubProblem ? `\nGitHub：${githubProblem}` : "") +
        "\n检查 ../nut108-signalrgb/dist 是否有不带 -rc 的 bin，或让网络能访问 api.github.com。",
    );
  }

  const target = join(outDir, "update.bin");
  if (chosen.kind === "remote") {
    console.log(`从 GitHub 下载正式版 ${chosen.tag} …`);
    download(chosen.binUrl, target);
    crossCheckRemoteSums(chosen.sumsUrl, chosen.name, sha256(target));
    const problem = vectorTableProblem(readFileSync(target), "update.bin");
    if (problem) {
      rmSync(target, { force: true });
      throw new Error(`${problem}\n已删除刚下载的 ${target}`);
    }
  } else {
    // 先验源文件再复制：坏包绝不覆盖 firmware/ 里那份好的 update.bin。
    const problem = vectorTableProblem(readFileSync(chosen.file), chosen.file);
    if (problem) {
      throw new Error(`${problem}\n拒绝把它复制成 firmware/update.bin`);
    }
    copyFileSync(chosen.file, target);
  }

  const stock = stockInfo();
  const stockTarget = join(outDir, "stock.bin");
  const stockProblem = vectorTableProblem(readFileSync(stock.file), stock.file);
  if (stockProblem) {
    throw new Error(`${stockProblem}\n拒绝把它复制成 firmware/stock.bin`);
  }
  copyFileSync(stock.file, stockTarget);

  const update = {
    version: chosen.version,
    size: readFileSync(target).length,
    sha256: sha256(target),
    sourceFile: chosen.sourceFile,
  };
  const manifest = buildManifest(update, stock);
  writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");

  for (const entry of manifest.entries) {
    console.log(
      `${entry.id.padEnd(6)} ${entry.version.padEnd(12)} ${String(entry.size).padStart(6)} B  ${entry.sha256.slice(0, 16)}…  ← ${entry.source_file}`,
    );
  }
  console.log(`已写入 ${manifestPath}`);
}

try {
  if (checkOnly) {
    verifyCommitted();
  } else {
    await sync();
  }
} catch (error) {
  console.error(String(error.message ?? error));
  process.exitCode = 1;
}
