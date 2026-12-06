/**
 * 从固件仓库（`lie-jiu/nut108-signalrgb`）的 GitHub Releases 取最新**正式版**版本号。
 *
 * 预发行版（`v69.x.y-rcN`）一律跳过：它们是刷机验证用的，版本检测只认正式版，
 * 否则界面会一直催着把键盘刷成 rc。拉列表后自己按 semver 排序，而不是用
 * `/releases/latest`——列表里还要看 `prerelease` 标记，且后续想加别的过滤规则
 * 时不必换接口。
 *
 * 只在 Tauri 宿主里真的发请求：浏览器预览（mock）返回固定值，避免 `ui-smoke`
 * 和预览依赖网络。请求失败一律「读不到版本」，不弹错、不阻止任何操作——版本
 * 检测是提示，不是门禁。
 */

import { latestFirmwareVersion } from "../lib/firmwareVersion";
import { isTauri } from "./client";

/** 最新固件版本（来自 release tag）。 */
export interface LatestFirmware {
  /** 去掉 `v` 前缀的版本号，例如 `69.2.1`。 */
  version: string;
  /** 原始 tag，例如 `v69.2.1`。 */
  tag: string;
  /** Release 页面地址。 */
  url: string | null;
  /** 发布时间（ISO 8601）。 */
  published_at: string | null;
  /** `github` = 真实请求；`mock` = 浏览器预览的固定值。 */
  source: "github" | "mock";
}

const REPO = "lie-jiu/nut108-signalrgb";
const RELEASES_URL = `https://api.github.com/repos/${REPO}/releases?per_page=30`;
const TIMEOUT_MS = 6000;
const CACHE_KEY = "nut108.firmware-latest";
/** 30 分钟：比 GitHub 未认证限额（60 次/小时/IP）宽松，也够「一天开几次」的用法。 */
const CACHE_TTL_MS = 30 * 60 * 1000;

/** 浏览器预览用的固定版本：mock 设备报 69.1.0，这里给正式版以便看到更新提示。 */
const MOCK_LATEST: LatestFirmware = {
  version: "69.2.1",
  tag: "v69.2.1",
  url: null,
  published_at: "2026-12-06T12:45:47Z",
  source: "mock",
};

/** GitHub 返回的 release 条目里我们关心的字段。 */
export interface ReleaseSummary {
  tag_name?: string;
  html_url?: string;
  published_at?: string;
  draft?: boolean;
  prerelease?: boolean;
}

/** 从 release 列表里挑出最高**正式版**；全是草稿/预发行或没有版本 tag 时返回 `null`。 */
export function pickLatestRelease(releases: readonly ReleaseSummary[]): LatestFirmware | null {
  const candidates = releases.filter(
    (release) => !release.draft && !release.prerelease && release.tag_name,
  );
  const version = latestFirmwareVersion(
    candidates.map((release) => release.tag_name ?? ""),
  );
  if (!version) {
    return null;
  }
  const matched = candidates.find(
    (release) => (release.tag_name ?? "").trim().replace(/^v/i, "") === version,
  );
  return {
    version,
    tag: matched?.tag_name ?? `v${version}`,
    url: matched?.html_url ?? null,
    published_at: matched?.published_at ?? null,
    source: "github",
  };
}

function readCache(now: number): LatestFirmware | null {
  try {
    const raw = sessionStorage.getItem(CACHE_KEY);
    if (!raw) {
      return null;
    }
    const cached = JSON.parse(raw) as { at?: number; data?: LatestFirmware };
    if (typeof cached.at !== "number" || now - cached.at > CACHE_TTL_MS || !cached.data) {
      return null;
    }
    return cached.data;
  } catch {
    return null;
  }
}

function writeCache(data: LatestFirmware, now: number): void {
  try {
    sessionStorage.setItem(CACHE_KEY, JSON.stringify({ at: now, data }));
  } catch {
    // 隐私模式 / 存储被禁用：只是少了缓存，不影响功能。
  }
}

/**
 * 取最新固件版本。
 *
 * @param force 忽略 30 分钟缓存（用户点「重新检测」时用）。
 *
 * # Errors
 *
 * 网络失败、限流或返回里没有可识别的版本。调用方应当静默降级。
 */
export async function fetchLatestFirmware(force = false): Promise<LatestFirmware> {
  if (!isTauri) {
    return MOCK_LATEST;
  }
  const now = Date.now();
  if (!force) {
    const cached = readCache(now);
    if (cached) {
      return cached;
    }
  }

  const controller = new AbortController();
  const timer = setTimeout(() => {
    controller.abort();
  }, TIMEOUT_MS);
  try {
    const response = await fetch(RELEASES_URL, {
      headers: { Accept: "application/vnd.github+json" },
      signal: controller.signal,
    });
    if (!response.ok) {
      throw new Error(
        response.status === 403 || response.status === 429
          ? "GitHub 接口被限流，稍后再试"
          : `GitHub 返回 ${response.status}`,
      );
    }
    const releases = (await response.json()) as ReleaseSummary[];
    const latest = pickLatestRelease(releases);
    if (!latest) {
      throw new Error("发布列表里没有可识别的版本标签");
    }
    writeCache(latest, now);
    return latest;
  } finally {
    clearTimeout(timer);
  }
}
