import { describe, expect, it } from "vitest";

import {
  compareFirmwareVersions,
  firmwareUpdateMessage,
  highestFirmwareVersion,
  isThirdPartyFirmware,
  latestFirmwareVersion,
  parseFirmwareVersion,
  resolveFirmwareUpdateState,
} from "./firmwareVersion";

describe("parseFirmwareVersion", () => {
  it("解析正式版与预发行版", () => {
    expect(parseFirmwareVersion("69.2.1")).toEqual({ major: 69, minor: 2, patch: 1, pre: [] });
    expect(parseFirmwareVersion("v69.2.1-rc1")).toEqual({
      major: 69,
      minor: 2,
      patch: 1,
      pre: ["rc1"],
    });
  });

  it("非版本串一律返回 null（原厂固件没有版本号）", () => {
    expect(parseFirmwareVersion("stock")).toBeNull();
    expect(parseFirmwareVersion("1.0.6")).not.toBeNull();
    expect(parseFirmwareVersion("")).toBeNull();
    expect(parseFirmwareVersion(null)).toBeNull();
  });
});

describe("compareFirmwareVersions", () => {
  it("逐段比较主/次/修订", () => {
    expect(compareFirmwareVersions("69.1.0", "69.2.0")).toBeLessThan(0);
    expect(compareFirmwareVersions("69.10.0", "69.9.9")).toBeGreaterThan(0);
    expect(compareFirmwareVersions("69.2.1", "69.2.1")).toBe(0);
  });

  it("rc 低于同号正式版，rc10 高于 rc9", () => {
    expect(compareFirmwareVersions("69.2.1-rc1", "69.2.1")).toBeLessThan(0);
    expect(compareFirmwareVersions("69.2.1-rc9", "69.2.1-rc10")).toBeLessThan(0);
    expect(compareFirmwareVersions("69.2.1-rc1", "69.2.0")).toBeGreaterThan(0);
  });

  it("无法解析时返回 0（不据此提示更新）", () => {
    expect(compareFirmwareVersions("stock", "69.2.1")).toBe(0);
  });
});

describe("第三方固件判定", () => {
  it("类型已知时以类型为准", () => {
    expect(isThirdPartyFirmware("signal-rgb", "69.1.0")).toBe(true);
    expect(isThirdPartyFirmware("stock", "69.9.9")).toBe(false);
  });

  it("类型未知时退回「版本号以 69 开头」", () => {
    expect(isThirdPartyFirmware("unknown", "69.2.1")).toBe(true);
    expect(isThirdPartyFirmware(undefined, "69.0.2")).toBe(true);
    expect(isThirdPartyFirmware(undefined, "70.1.0")).toBe(false);
    expect(isThirdPartyFirmware(null, null)).toBe(false);
  });
});

describe("latestFirmwareVersion / highestFirmwareVersion", () => {
  it("忽略 v 前缀与非版本 tag", () => {
    expect(latestFirmwareVersion(["v69.1.0-rc1", "nightly", "v69.2.1-rc1"])).toBe("69.2.1-rc1");
    expect(latestFirmwareVersion(["nightly"])).toBeNull();
  });

  it("两个候选取高，空白按缺失处理", () => {
    expect(highestFirmwareVersion("69.2.1-rc1", "69.2.0-rc1")).toBe("69.2.1-rc1");
    expect(highestFirmwareVersion(null, "69.2.1-rc1")).toBe("69.2.1-rc1");
    expect(highestFirmwareVersion(null, null)).toBeNull();
  });
});

describe("resolveFirmwareUpdateState", () => {
  const base = {
    bundledVersion: "69.2.1",
    remoteVersion: "69.2.1",
    deviceKind: "signal-rgb" as const,
  };

  it("设备旧于目标 → 提示更新", () => {
    const state = resolveFirmwareUpdateState({ ...base, deviceVersion: "69.1.0" });
    expect(state.outdated).toBe(true);
    expect(state.targetVersion).toBe("69.2.1");
    expect(firmwareUpdateMessage(state)).toContain("一键更新");
  });

  it("设备已是目标或更新 → 不提示", () => {
    expect(
      resolveFirmwareUpdateState({ ...base, deviceVersion: "69.2.1" }).outdated,
    ).toBe(false);
    expect(resolveFirmwareUpdateState({ ...base, deviceVersion: "69.3.0" }).outdated).toBe(false);
  });

  it("原厂固件不检测", () => {
    const state = resolveFirmwareUpdateState({
      ...base,
      deviceKind: "stock",
      deviceVersion: "69.1.0",
    });
    expect(state.thirdParty).toBe(false);
    expect(state.outdated).toBe(false);
    expect(firmwareUpdateMessage(state)).toBeNull();
  });

  it("远端比内置新时，文案说明一键更新到不了远端", () => {
    const state = resolveFirmwareUpdateState({
      ...base,
      deviceVersion: "69.2.0",
      remoteVersion: "69.2.2",
    });
    expect(state.remoteAheadOfBundle).toBe(true);
    expect(state.targetVersion).toBe("69.2.2");
    const message = firmwareUpdateMessage(state);
    expect(message).toContain("更新程序");
    expect(message).toContain("69.2.1");
  });

  it("设备停在 rc、目标已是正式版时也要提示（rc 低于同号正式版）", () => {
    const state = resolveFirmwareUpdateState({
      ...base,
      deviceVersion: "69.2.1-rc1",
    });
    expect(state.outdated).toBe(true);
    expect(state.targetVersion).toBe("69.2.1");
  });

  it("读不到远端时用内置版本兜底", () => {
    const state = resolveFirmwareUpdateState({
      ...base,
      deviceVersion: "69.1.0",
      remoteVersion: null,
    });
    expect(state.outdated).toBe(true);
    expect(state.targetVersion).toBe("69.2.1");
  });
});
