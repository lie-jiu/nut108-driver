import { describe, expect, it } from "vitest";

import { pickLatestRelease, type ReleaseSummary } from "./github";

/** 默认是**正式版**；要造预发行版就显式传 `prerelease: true`。 */
const release = (tag: string, extra: Partial<ReleaseSummary> = {}): ReleaseSummary => ({
  tag_name: tag,
  html_url: `https://example.invalid/${tag}`,
  published_at: "2026-12-06T00:00:00Z",
  prerelease: false,
  draft: false,
  ...extra,
});

describe("pickLatestRelease", () => {
  it("按版本号取最高的正式版，而不是列表里的第一条", () => {
    const latest = pickLatestRelease([
      release("v69.2.0"),
      release("v69.2.1"),
      release("v69.1.1"),
    ]);
    expect(latest?.version).toBe("69.2.1");
    expect(latest?.tag).toBe("v69.2.1");
    expect(latest?.url).toBe("https://example.invalid/v69.2.1");
    expect(latest?.source).toBe("github");
  });

  it("预发行版一律跳过，哪怕版本号更高", () => {
    const latest = pickLatestRelease([
      release("v69.2.2-rc1", { prerelease: true }),
      release("v69.2.1"),
      release("v69.2.0"),
    ]);
    expect(latest?.version).toBe("69.2.1");
  });

  it("跳过草稿、无 tag 与非版本 tag", () => {
    const latest = pickLatestRelease([
      release("v69.9.9", { draft: true }),
      { html_url: "x" },
      release("nightly"),
      release("v69.2.1"),
    ]);
    expect(latest?.version).toBe("69.2.1");
  });

  it("只有预发行版时返回 null（不把 rc 当成正式版）", () => {
    expect(
      pickLatestRelease([
        release("v69.2.1-rc10", { prerelease: true }),
        release("v69.2.0-rc1", { prerelease: true }),
      ]),
    ).toBeNull();
  });

  it("没有可用条目返回 null", () => {
    expect(pickLatestRelease([])).toBeNull();
    expect(pickLatestRelease([release("looks-good")])).toBeNull();
  });
});
