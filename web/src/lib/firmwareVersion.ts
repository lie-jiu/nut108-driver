/**
 * 固件版本比较与「该不该提示更新」的判定。
 *
 * 两套编号不要混：
 * - `nut108-signalrgb` 第三方固件：`69.x.y[-rcN]`，界面上的「一键更新」就是它；
 * - 厂商原厂固件：没有公开版本号，**不做版本检测**，也不提示更新。
 *
 * 识别第三方固件用两条冗余信号：`firmware_kind === "signal-rgb"`（`0x21`
 * 返回的类型字节，权威）或版本号以 `69` 开头（用户侧可读的约定）。任意一条
 * 成立即视为第三方固件；两条都不成立就不比较、不提示。
 */

import type { FirmwareKind } from "../api/types";

/** 解析后的版本：主/次/修订 + 预发行标识（`rc1` 等，空数组表示正式版）。 */
export interface ParsedFirmwareVersion {
  major: number;
  minor: number;
  patch: number;
  pre: string[];
}

const VERSION_PATTERN = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/;

/** 解析 `69.2.1-rc1` 这类版本号；不合法返回 `null`（调用方一律按「不比较」处理）。 */
export function parseFirmwareVersion(text: string | null | undefined): ParsedFirmwareVersion | null {
  if (!text) {
    return null;
  }
  const match = VERSION_PATTERN.exec(text.trim().replace(/^v/i, ""));
  if (!match) {
    return null;
  }
  return {
    major: Number.parseInt(match[1]!, 10),
    minor: Number.parseInt(match[2]!, 10),
    patch: Number.parseInt(match[3]!, 10),
    pre: match[4] ? match[4].split(".") : [],
  };
}

/** 预发行标识逐段比较：数字段按数值、其余按字典序，纯数字段小于字母段。 */
function comparePre(left: string[], right: string[]): number {
  if (left.length === 0 && right.length === 0) {
    return 0;
  }
  // 有预发行标识的版本一定小于同号的正式版。
  if (left.length === 0) {
    return 1;
  }
  if (right.length === 0) {
    return -1;
  }
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const a = left[index];
    const b = right[index];
    if (a === undefined) {
      return -1;
    }
    if (b === undefined) {
      return 1;
    }
    const numeric = /^\d+$/.test(a) && /^\d+$/.test(b);
    if (numeric) {
      const diff = Number(a) - Number(b);
      if (diff !== 0) {
        return diff < 0 ? -1 : 1;
      }
      continue;
    }
    if (/^\d+$/.test(a) !== /^\d+$/.test(b)) {
      return /^\d+$/.test(a) ? -1 : 1;
    }
    // `rc9` → `rc10` 这类「同前缀 + 数字」按数值比：语义化版本规范会按字典序
    // 认定 rc10 < rc9，但固件 tag 的实际用法是迭代编号，必须按数字走。
    const suffixed = /^([A-Za-z-]+)(\d+)$/;
    const leftSuffix = suffixed.exec(a);
    const rightSuffix = suffixed.exec(b);
    if (leftSuffix && rightSuffix && leftSuffix[1] === rightSuffix[1]) {
      const diff = Number(leftSuffix[2]) - Number(rightSuffix[2]);
      if (diff !== 0) {
        return diff < 0 ? -1 : 1;
      }
      continue;
    }
    if (a !== b) {
      return a < b ? -1 : 1;
    }
  }
  return 0;
}

/**
 * 比较两个版本号：`<0` 表示左旧、`0` 相等、`>0` 左新。
 * 任一侧无法解析时返回 `0`（当作「无法判断」，不要据此提示更新）。
 */
export function compareFirmwareVersions(left: string, right: string): number {
  const a = parseFirmwareVersion(left);
  const b = parseFirmwareVersion(right);
  if (!a || !b) {
    return 0;
  }
  for (const key of ["major", "minor", "patch"] as const) {
    if (a[key] !== b[key]) {
      return a[key] < b[key] ? -1 : 1;
    }
  }
  return comparePre(a.pre, b.pre);
}

/** 是否是第三方（nut108-signalrgb）固件：类型已知，或版本号以 69 开头。 */
export function isThirdPartyFirmware(
  kind: FirmwareKind | null | undefined,
  version: string | null | undefined,
): boolean {
  if (kind === "signal-rgb") {
    return true;
  }
  if (kind === "stock") {
    // 原厂固件哪怕版本号长得像 69 也不参与检测。
    return false;
  }
  // `unknown` / 未上报：退回用户侧约定——第三方固件的版本号以 69 开头。
  return /^69(\.|$)/.test((version ?? "").trim());
}

/** 从一组版本号里取最高的一个（忽略无法解析的项）。 */
export function latestFirmwareVersion(candidates: readonly string[]): string | null {
  let best: string | null = null;
  for (const candidate of candidates) {
    const text = candidate.trim().replace(/^v/i, "");
    if (!parseFirmwareVersion(text)) {
      continue;
    }
    if (best === null || compareFirmwareVersions(text, best) > 0) {
      best = text;
    }
  }
  return best;
}

/** 两个版本里较高者（任一为空则取另一个）。 */
export function highestFirmwareVersion(...versions: (string | null | undefined)[]): string | null {
  let best: string | null = null;
  for (const version of versions) {
    if (!version || !parseFirmwareVersion(version)) {
      continue;
    }
    if (best === null || compareFirmwareVersions(version, best) > 0) {
      best = version;
    }
  }
  return best;
}

/** 设备固件、内置固件、远端最新三者的判定结果。 */
export interface FirmwareUpdateState {
  /** 设备上报的固件版本。 */
  deviceVersion: string | null;
  /** 是否第三方固件（原厂固件不检测）。 */
  thirdParty: boolean;
  /** 程序内置的更新固件版本。 */
  bundledVersion: string | null;
  /** GitHub Releases 上的最新版本（读不到时为 null）。 */
  remoteVersion: string | null;
  /** 一键更新可达到的目标版本：内置与远端取高。 */
  targetVersion: string | null;
  /** 设备固件是否低于目标版本。 */
  outdated: boolean;
  /** 远端是否已超过程序内置版本（一键更新刷不到远端最新）。 */
  remoteAheadOfBundle: boolean;
}

/**
 * 计算「是否该提示更新」。
 *
 * `deviceKind` 优先用设备上报的类型；拿不到时退回版本号前缀判断。
 */
export function resolveFirmwareUpdateState(input: {
  deviceVersion: string | null | undefined;
  deviceKind?: FirmwareKind | null;
  bundledVersion: string | null | undefined;
  remoteVersion: string | null | undefined;
}): FirmwareUpdateState {
  const deviceVersion = input.deviceVersion?.trim() || null;
  const bundledVersion = input.bundledVersion?.trim() || null;
  const remoteVersion = input.remoteVersion?.trim() || null;
  const thirdParty = deviceVersion
    ? isThirdPartyFirmware(input.deviceKind, deviceVersion)
    : false;
  const targetVersion = highestFirmwareVersion(bundledVersion, remoteVersion);
  const outdated =
    thirdParty &&
    deviceVersion !== null &&
    targetVersion !== null &&
    compareFirmwareVersions(deviceVersion, targetVersion) < 0;
  const remoteAheadOfBundle =
    bundledVersion !== null &&
    remoteVersion !== null &&
    compareFirmwareVersions(remoteVersion, bundledVersion) > 0;
  return {
    deviceVersion,
    thirdParty,
    bundledVersion,
    remoteVersion,
    targetVersion,
    outdated,
    remoteAheadOfBundle,
  };
}

/** 更新提示文案（Toast 与面板共用），`null` 表示无需提示。 */
export function firmwareUpdateMessage(state: FirmwareUpdateState): string | null {
  if (!state.outdated || !state.deviceVersion || !state.targetVersion) {
    return null;
  }
  if (state.remoteAheadOfBundle && state.remoteVersion) {
    return `键盘固件 ${state.deviceVersion} 有新版本 ${state.remoteVersion}（本程序内置 ${state.bundledVersion}）：请更新程序，或在高级选项里刷该版本`;
  }
  return `键盘固件 ${state.deviceVersion} 有新版本 ${state.targetVersion}：设备 → 刷机（DFU）→ 一键更新`;
}
