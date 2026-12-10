// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Dialog } from "./Dialog";
import { Select } from "./Select";
import { Slider } from "./Slider";
import { Switch } from "./Switch";

// Radix 在 jsdom 里缺的几个 DOM 能力，补上否则组件直接抛错
Element.prototype.scrollIntoView = () => {};
Element.prototype.hasPointerCapture = () => false;
Element.prototype.releasePointerCapture = () => {};
globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

afterEach(() => {
  cleanup();
});

describe("Slider", () => {
  it("无可见标题时用 aria-label 暴露可访问名称", () => {
    render(<Slider value={10} min={0} max={100} onChange={() => {}} ariaLabel="亮度" />);
    expect(screen.getByLabelText("亮度")).toBeTruthy();
  });

  it("键盘右方向键按 step 递增并回调", () => {
    const onChange = vi.fn();
    render(<Slider value={10} min={0} max={100} step={5} onChange={onChange} ariaLabel="亮度" />);
    const thumb = screen.getByLabelText("亮度");
    fireEvent.keyDown(thumb, { key: "ArrowRight" });
    expect(onChange).toHaveBeenCalledWith(15);
  });

  it("禁用时不响应键盘", () => {
    const onChange = vi.fn();
    render(
      <Slider value={10} min={0} max={100} onChange={onChange} ariaLabel="亮度" disabled />,
    );
    fireEvent.keyDown(screen.getByLabelText("亮度"), { key: "ArrowRight" });
    expect(onChange).not.toHaveBeenCalled();
  });
});

describe("Dialog", () => {
  it("关闭时不渲染任何内容", () => {
    render(
      <Dialog open={false} onOpenChange={() => {}} title="确认">
        正文
      </Dialog>,
    );
    expect(screen.queryByText("确认")).toBeNull();
  });

  it("打开时渲染标题与正文，Esc 关闭回调", () => {
    const onOpenChange = vi.fn();
    render(
      <Dialog open onOpenChange={onOpenChange} title="写入设备" description="本次改动 1 个键位">
        <p>正文</p>
      </Dialog>,
    );
    expect(screen.getByText("写入设备")).toBeTruthy();
    expect(screen.getByText("本次改动 1 个键位")).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("模态内容带 data-modal，供全局快捷键判断「确认框开着」", () => {
    render(
      <Dialog open onOpenChange={() => {}} title="写入设备">
        <p>正文</p>
      </Dialog>,
    );
    // `Ctrl/⌘+1…8` 靠这个属性避让；Popover 不标，所以普通弹层不会吞掉快捷键。
    expect(document.querySelectorAll("[data-modal]").length).toBe(1);
  });
});

describe("Select", () => {
  it("触发器回显当前选中项的文案", () => {
    render(
      <Select
        value="effect:2"
        onChange={() => {}}
        ariaLabel="灯效"
        options={[
          { value: "effect:1", label: "单色常亮" },
          { value: "effect:2", label: "单色呼吸" },
        ]}
      />,
    );
    expect(screen.getByLabelText("灯效").textContent).toContain("单色呼吸");
  });
});

describe("Switch", () => {
  it("点击切换并回调新值", () => {
    const onChange = vi.fn();
    render(<Switch checked={false} onChange={onChange} label="实时预览" />);
    fireEvent.click(screen.getByLabelText("实时预览"));
    expect(onChange).toHaveBeenCalledWith(true);
  });
});
