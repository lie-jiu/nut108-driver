import type { ReactNode } from "react";

import { useModeSwitch } from "../features/lighting/useModeSwitch";
import { useWorkspace, type WorkspaceMode } from "../store/workspace";
import { TabsList, TabsRoot, TabsTrigger } from "../ui/Tabs";
import {
  ChipIcon,
  DownloadIcon,
  FolderIcon,
  KeyboardIcon,
  LayersIcon,
  MusicIcon,
  PaletteIcon,
  SparkIcon,
} from "../ui/icons";

const ITEMS: Array<{ value: WorkspaceMode; label: string; icon: ReactNode }> = [
  { value: "remap", label: "改键", icon: <KeyboardIcon size={16} /> },
  { value: "lighting", label: "灯效", icon: <SparkIcon size={16} /> },
  { value: "paint", label: "上色", icon: <PaletteIcon size={16} /> },
  { value: "rhythm", label: "律动", icon: <MusicIcon size={16} /> },
  { value: "macros", label: "宏", icon: <LayersIcon size={16} /> },
  { value: "profiles", label: "方案", icon: <FolderIcon size={16} /> },
  { value: "device", label: "设备", icon: <ChipIcon size={16} /> },
  // 刷机单独一页：它要整屏放引导，也和日常写设备不是一类动作。
  { value: "dfu", label: "刷机", icon: <DownloadIcon size={16} /> },
];

/** 顶部模式导航：8 个一级上下文，配置全部落在底部配置坞，舞台保持干净（刷机页除外）。 */
export function ModeRail() {
  const mode = useWorkspace((state) => state.mode);
  const switchMode = useModeSwitch();

  return (
    <nav
      className="rail-surface flex h-[var(--moderail-h)] shrink-0 items-center overflow-x-auto px-3"
      aria-label="工作台上下文"
    >
      <TabsRoot
        value={mode}
        onValueChange={(value) => {
          void switchMode(value as WorkspaceMode);
        }}
      >
        <TabsList className="w-max">
          {ITEMS.map((item) => (
            <TabsTrigger
              key={item.value}
              value={item.value}
              testId={`mode-${item.value}`}
              className="shrink-0 whitespace-nowrap"
            >
              {item.icon}
              {item.label}
            </TabsTrigger>
          ))}
        </TabsList>
      </TabsRoot>
    </nav>
  );
}
