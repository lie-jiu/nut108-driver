import { describe, expect, it } from "vitest";

import { hasPaintDrag, isEraseDrag, parsePaintDrag, readPaintDrag, writePaintDrag } from "./paintDrag";

function fakeTransfer(): DataTransfer {
  const data = new Map<string, string>();
  return {
    get types(): readonly string[] {
      return [...data.keys()];
    },
    setData(type: string, value: string): void {
      data.set(type.toLowerCase(), value);
    },
    getData(type: string): string {
      return data.get(type.toLowerCase()) ?? "";
    },
    effectAllowed: "none",
    dropEffect: "none",
  } as unknown as DataTransfer;
}

describe("拖拽上色载荷", () => {
  it("同时写入自定义 MIME 与 text/plain，并设置 copy", () => {
    const transfer = fakeTransfer();
    writePaintDrag(transfer, { h: 36, s: 235 });
    expect(transfer.types).toContain("application/x-nut108-paint");
    expect(transfer.types).toContain("text/plain");
    expect(transfer.effectAllowed).toBe("copy");
    expect(parsePaintDrag(readPaintDrag(transfer))).toEqual({ h: 36, s: 235 });
    expect(hasPaintDrag(transfer)).toBe(true);
  });

  it("删除色写入 erase 标记", () => {
    const transfer = fakeTransfer();
    writePaintDrag(transfer, null);
    const raw = readPaintDrag(transfer);
    expect(isEraseDrag(raw)).toBe(true);
    expect(parsePaintDrag(raw)).toBeNull();
  });

  it("自定义 MIME 丢失时仍能从 text/plain 读到", () => {
    const transfer = fakeTransfer();
    transfer.setData("text/plain", JSON.stringify({ h: 196, s: 230 }));
    expect(hasPaintDrag(transfer)).toBe(true);
    expect(parsePaintDrag(readPaintDrag(transfer))).toEqual({ h: 196, s: 230 });
  });

  it("普通文本拖拽被识别为非上色载荷内容", () => {
    const transfer = fakeTransfer();
    transfer.setData("text/plain", "hello");
    // dragover 阶段按 types 放行，drop 时 parsePaintDrag 会拒绝非 JSON 文本。
    expect(hasPaintDrag(transfer)).toBe(true);
    expect(parsePaintDrag(readPaintDrag(transfer))).toBeNull();
    expect(isEraseDrag("hello")).toBe(false);
  });

  it("空或 null dataTransfer 安全返回", () => {
    expect(hasPaintDrag(null)).toBe(false);
    expect(readPaintDrag(null)).toBe("");
  });
});
