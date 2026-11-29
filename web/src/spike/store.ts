import { create } from "zustand";

interface SelectionState {
  selected: number | null;
  mode: "3d" | "2d";
  setSelected: (keyIndex: number | null) => void;
  setMode: (mode: "3d" | "2d") => void;
}

/** 只存 UI 草稿：选中键与视图模式。设备真相来自 Rust 快照。 */
export const useSelection = create<SelectionState>((set) => ({
  selected: null,
  mode: "3d",
  setSelected: (keyIndex) => {
    set({ selected: keyIndex });
  },
  setMode: (mode) => {
    set({ mode });
  },
}));
