import type { ReactNode } from "react";

import { useModeSwitch } from "../features/lighting/useModeSwitch";
import { useApp } from "../store/app";
import { useWorkspace, type WorkspaceMode } from "../store/workspace";
import { Badge } from "../ui/Badge";
import { Tooltip } from "../ui/Tooltip";
import { TabsList, TabsRoot, TabsTrigger } from "../ui/Tabs";
import {
  ChipIcon,
  DownloadIcon,
  FolderIcon,
  KeyboardIcon,
  LayersIcon,
  MusicIcon,
  PaletteIcon,
  SnakeIcon,
  SparkIcon,
} from "../ui/icons";

const ITEMS: Array<{ value: WorkspaceMode; label: string; icon: ReactNode }> = [
  { value: "remap", label: "改键", icon: <KeyboardIcon size={16} /> },
  { value: "lighting", label: "灯效", icon: <SparkIcon size={16} /> },
  { value: "paint", label: "上色", icon: <PaletteIcon size={16} /> },
  { value: "rhythm", label: "律动", icon: <MusicIcon size={16} /> },
  { value: "snake", label: "贪吃蛇", icon: <SnakeIcon size={16} /> },
  { value: "macros", label: "宏", icon: <LayersIcon size={16} /> },
  { value: "profiles", label: "方案", icon: <FolderIcon size={16} /> },
  { value: "device", label: "设备", icon: <ChipIcon size={16} /> },
  // 刷机单独一页：它要整屏放引导，也和日常写设备不是一类动作。
  { value: "dfu", label: "刷机", icon: <DownloadIcon size={16} /> },
];

/** 快捷键提示按平台换修饰键：Windows/Linux 用 Ctrl，macOS 用 ⌘。 */
function shortcutHint(index: number, onMac: boolean): string {
  return `${onMac ? "⌘" : "Ctrl+"}${index + 1}`;
}

/**
 * 顶部模式导航：8 个一级上下文，配置全部落在底部配置坞，舞台保持干净（刷机页除外）。
 *
 * 每一项带脏点（该上下文有未写入的草稿）与快捷键提示；右侧汇总「几处未保存」，
 * 切上下文前就知道会不会丢东西。
 */
export function ModeRail() {
  const mode = useWorkspace((state) => state.mode);
  const dirtyModes = useWorkspace((state) => state.dirtyModes);
  const platform = useApp((state) => state.platform);
  const switchMode = useModeSwitch();
  const onMac = platform === "macos";

  const dirtyLabels = ITEMS.filter((item) => dirtyModes[item.value]).map((item) => item.label);

  return (
    <nav
      className="rail-surface flex h-[var(--moderail-h)] shrink-0 items-center"
      aria-label="工作台上下文"
    >
      <div className="mx-auto flex w-full max-w-[var(--shell-max)] items-center overflow-x-auto px-[var(--gutter-x)]">
      <TabsRoot
        value={mode}
        onValueChange={(value) => {
          void switchMode(value as WorkspaceMode);
        }}
        className="min-w-0"
      >
        <TabsList className="w-max">
          {ITEMS.map((item, index) => (
            <TabsTrigger
              key={item.value}
              value={item.value}
              testId={`mode-${item.value}`}
              title={`${item.label}（${shortcutHint(index, onMac)}）`}
              className="shrink-0 whitespace-nowrap"
            >
              {item.icon}
              {item.label}
              {dirtyModes[item.value] ? (
                <span
                  aria-label="有未保存的改动"
                  data-testid={`mode-dirty-${item.value}`}
                  className="ml-0.5 inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-warning"
                />
              ) : null}
            </TabsTrigger>
          ))}
        </TabsList>
      </TabsRoot>

      <div className="ml-auto flex shrink-0 items-center gap-3 pl-3">
        {dirtyLabels.length > 0 ? (
          <Tooltip
            label={`${dirtyLabels.join("、")}有草稿没写入设备；切到对应上下文点「应用并保存」`}
            side="bottom"
          >
            <span>
              <Badge tone="warning" testId="dirty-summary">
                未保存 {dirtyLabels.length} 项
              </Badge>
            </span>
          </Tooltip>
        ) : (
          <span className="hidden text-xs text-faint lg:inline">
            {onMac ? "⌘1–9" : "Ctrl+1–9"} 切换上下文
          </span>
        )}
      </div>
      </div>
    </nav>
  );
}
