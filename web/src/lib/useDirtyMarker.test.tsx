// @vitest-environment jsdom
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { useDirtyMarker } from "./useDirtyMarker";
import { useWorkspace, WORKSPACE_MODES } from "../store/workspace";

function allClean(): Record<string, boolean> {
  return Object.fromEntries(WORKSPACE_MODES.map((mode) => [mode, false]));
}

function resetDirty(): void {
  useWorkspace.setState({ dirtyModes: allClean() as never });
}

/** 只挂一个登记器，模拟某个模式的配置页。 */
function Marker({ dirty, keep }: { dirty: boolean; keep: boolean }) {
  useDirtyMarker("lighting", dirty, keep);
  return null;
}

afterEach(() => {
  cleanup();
  resetDirty();
});

describe("useDirtyMarker", () => {
  it("挂载即登记，dirty 变回 false 时清掉", () => {
    const view = render(<Marker dirty keep={true} />);
    expect(useWorkspace.getState().dirtyModes.lighting).toBe(true);

    view.rerender(<Marker dirty={false} keep={true} />);
    expect(useWorkspace.getState().dirtyModes.lighting).toBe(false);
  });

  it("草稿活在 store 里时，卸载后脏点必须留下", () => {
    const view = render(<Marker dirty keep={true} />);
    view.unmount();
    // 该模式的草稿在 `remapDraft` / store 里，切走仍能回来接着写：藏掉脏点等于骗人。
    expect(useWorkspace.getState().dirtyModes.lighting).toBe(true);
  });

  it("草稿随组件销毁时，卸载顺手清掉脏点", () => {
    const view = render(<Marker dirty keep={false} />);
    view.unmount();
    expect(useWorkspace.getState().dirtyModes.lighting).toBe(false);
  });
});
