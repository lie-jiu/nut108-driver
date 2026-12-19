import { useEffect, useRef, useState, type ReactNode } from "react";

import { DockLighting } from "../features/lighting/DockLighting";
import { useModeSwitch } from "../features/lighting/useModeSwitch";
import { PaintPresetPicker } from "../features/paint/PaintPresetPicker";
import { PaintSwatches } from "../features/paint/PaintSwatches";
import { DockRhythm } from "../features/rhythm/DockRhythm";
import { DockSnake } from "../features/snake/DockSnake";
import { useApp } from "../store/app";
import { useWorkspace, type WorkspaceMode } from "../store/workspace";
import { ChevronDownIcon, MusicIcon, SnakeIcon, SparkIcon } from "../ui/icons";
import { DockActionsContext } from "./DockActions";

interface RowProps {
  children: ReactNode;
  /** 右侧动作区：状态 + 次要动作 + 唯一主 CTA，竖向堆叠、底部对齐。 */
  actions?: ReactNode;
  /**
   * 整行按内容宽度居中，而不是铺满内容区。
   *
   * 给「控件列少、但横向会被拉开」的上下文用（律动只有三列 + 动作列）。开了以后
   * 这一行会收在 3D 键盘的横向轮廓之内，中间不再留一大段空档。
   */
  center?: boolean;
}

/**
 * 配置坞里的一行：左侧横排控件组，右侧固定宽度的动作列。
 *
 * 动作列带左分隔线且撑满坞高，所以「应用并保存」在不同模式里都停在同一个位置，
 * 换模式不需要重新找主 CTA。
 */
export function DockRow({ children, actions, center = false }: RowProps) {
  return (
    <div
      className={`flex min-h-full items-stretch gap-4 ${
        center ? "mx-auto w-fit max-w-full" : "w-full"
      }`}
    >
      {/* self-center：控件组在坞内垂直居中，空档上下均分；换行成两三行时整块一起居中 */}
      <div
        className={`flex min-w-0 flex-wrap content-center items-start gap-x-6 gap-y-3 self-center ${
          center ? "flex-none" : "flex-1"
        }`}
      >
        {children}
      </div>
      {actions === undefined ? null : (
        <div className="flex w-[212px] shrink-0 flex-col items-stretch border-l border-stroke pl-4">
          {/* 竖向同样居中，空档与左侧控件上下对称；内容超高时 sticky 保证主 CTA 不被滚出屏幕 */}
          <div className="sticky bottom-0 my-auto flex flex-col items-stretch gap-2">{actions}</div>
        </div>
      )}
    </div>
  );
}

export const MODE_META: Array<{
  value: WorkspaceMode;
  label: string;
  hint: string;
  icon: ReactNode;
}> = [
  { value: "lighting", label: "灯效", hint: "固件灯效与参数", icon: <SparkIcon size={16} /> },
  { value: "rhythm", label: "律动", hint: "音乐频谱驱动灯光", icon: <MusicIcon size={16} /> },
  { value: "snake", label: "贪吃蛇", hint: "主机侧 AI 小游戏", icon: <SnakeIcon size={16} /> },
];

function modeMeta(mode: WorkspaceMode) {
  return MODE_META.find((item) => item.value === mode) ?? MODE_META[0]!;
}

/**
 * 折叠式模式选择器：默认只占一行「当前模式」按钮。
 *
 * 展开层绝对定位浮在配置页之上，不参与布局，所以展开/收起不会改变配置页高度，
 * 键盘与画布尺寸也就不会跟着跳。改键、上色、上色预设、设备、刷机都不在这里。
 */
function ModePicker() {
  const mode = useWorkspace((state) => state.mode);
  const dirtyModes = useWorkspace((state) => state.dirtyModes);
  const switchMode = useModeSwitch();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const current = modeMeta(mode);

  useEffect(() => {
    if (!open) {
      return;
    }
    function onPointerDown(event: MouseEvent): void {
      if (root.current && !root.current.contains(event.target as Node)) {
        setOpen(false);
      }
    }
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        setOpen(false);
      }
    }
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  return (
    <div ref={root} className="relative shrink-0">
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        data-testid="mode-picker-trigger"
        className="flex h-8 items-center gap-2 rounded-sm border border-stroke bg-surface-2 px-2.5 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-stroke-strong"
        onClick={() => {
          setOpen((value) => !value);
        }}
      >
        <span aria-hidden="true" className="text-accent">
          {current.icon}
        </span>
        <span className="text-xs text-faint">当前模式</span>
        <span>{current.label}</span>
        {dirtyModes[mode] ? (
          <span
            aria-label="有未保存的改动"
            className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-warning"
          />
        ) : null}
        <ChevronDownIcon size={14} />
      </button>

      {open ? (
        <div
          className="overlay absolute top-full left-0 z-[var(--z-dock-overlay)] mt-1 w-[288px] p-1.5"
          role="listbox"
          aria-label="选择模式"
          data-testid="mode-picker-menu"
        >
          {MODE_META.map((item, index) => {
            const active = item.value === mode;
            return (
              <button
                key={item.value}
                type="button"
                role="option"
                aria-selected={active}
                data-testid={`mode-${item.value}`}
                className={`flex w-full items-center gap-2 rounded-xs px-2 py-1.5 text-left transition-colors duration-[var(--dur-fast)] ${
                  active ? "bg-accent-soft text-accent" : "text-ink hover:bg-surface-3"
                }`}
                onClick={() => {
                  setOpen(false);
                  void switchMode(item.value);
                }}
              >
                <span aria-hidden="true" className={active ? "text-accent" : "text-ink-2"}>
                  {item.icon}
                </span>
                <span className="flex min-w-0 flex-1 flex-col leading-tight">
                  <span className="text-sm">{item.label}</span>
                  <span className="truncate text-xs text-faint">{item.hint}</span>
                </span>
                {dirtyModes[item.value] ? (
                  <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-warning" />
                ) : null}
                <kbd className="shrink-0 text-[11px] text-faint">
                  {index + 1}
                </kbd>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

/** 底栏常驻的上色通道：色块只拖不点（点击提示拖动），旁边是上色预设入口。 */
function DockPaintStrip() {
  const paintColor = useWorkspace((state) => state.paintColor);
  const paintErase = useWorkspace((state) => state.paintErase);
  const notify = useApp((state) => state.notify);

  return (
    <div className="flex min-w-0 shrink-0 items-center gap-2 select-none">
      <span className="hidden shrink-0 text-xs text-faint xl:inline">拖色到键帽上色</span>
      <PaintSwatches
        active={paintColor}
        eraseActive={paintErase}
        draggable
        showActive={false}
        compact
        nowrap
        onPick={() => {
          notify("info", "按住色块拖到键帽上松手即可上色；点击不会选中颜色。");
        }}
        onErase={() => {
          notify("info", "把删除色拖到键帽上即可清除该键上色。");
        }}
      />
      <PaintPresetPicker />
    </div>
  );
}

/**
 * 底部配置坞：折叠式模式选择器 + 固定高度配置页。
 *
 * 配置页高度对所有模式统一（`--dock-h`），内容超出在内部滚动；切模式时整块卸载
 * 重挂载，画布高度不变，3D 键盘不缩放。
 */
export function Dock() {
  const mode = useWorkspace((state) => state.mode);
  const ref = useRef<HTMLElement>(null);
  const [actionsSlot, setActionsSlot] = useState<HTMLDivElement | null>(null);

  // Toast 必须停在配置坞之上：把坞高写进 CSS 变量，ToastHost 用它定位。
  useEffect(() => {
    const element = ref.current;
    if (!element) {
      return;
    }
    const apply = () => {
      document.documentElement.style.setProperty(
        "--toast-offset",
        `${Math.round(element.getBoundingClientRect().height) + 16}px`,
      );
    };
    apply();
    const observer = new ResizeObserver(apply);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, []);

  return (
    <section
      ref={ref}
      className="dock-surface flex shrink-0 flex-col"
      aria-label="当前模式配置"
      data-testid="dock"
    >
      <div className="dock-modebar flex shrink-0 items-center gap-3 border-b border-stroke px-[var(--shell-inset)]">
        <ModePicker />
        {/* 有改动的模式把保存/丢弃动作投到这里，紧贴模式选择器右侧 */}
        <div
          ref={setActionsSlot}
          className="flex min-w-0 items-center gap-2"
          data-testid="dock-mode-actions"
        />
        <div className="ml-auto flex min-w-0 shrink-0 items-center gap-3">
          <DockPaintStrip />
        </div>
      </div>

      <div
        key={mode}
        className="dock-pane flex min-h-0 flex-1 flex-col overflow-y-auto px-0 py-3"
      >
        <div className="mx-auto flex w-full max-w-[var(--shell-max)] flex-1 flex-col px-[var(--gutter-x)]">
          <DockActionsContext.Provider value={actionsSlot}>
            {mode === "lighting" ? <DockLighting /> : null}
            {mode === "rhythm" ? <DockRhythm /> : null}
            {mode === "snake" ? <DockSnake /> : null}
          </DockActionsContext.Provider>
        </div>
      </div>
    </section>
  );
}
