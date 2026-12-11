import type { MacroAction } from "../../api/types";
import { actionBytes } from "../../lib/macros";
import { Button } from "../../ui/Button";
import { IconButton } from "../../ui/IconButton";
import { NumberInput } from "../../ui/NumberInput";
import { SearchableSelect } from "../../ui/SearchableSelect";
import { Select, type SelectOption } from "../../ui/Select";
import { TrashIcon } from "../../ui/icons";

const KIND_OPTIONS: SelectOption[] = [
  { value: "tap", label: "点按" },
  { value: "down", label: "按下" },
  { value: "up", label: "抬起" },
  { value: "delay", label: "延迟" },
];

interface Props {
  slot: number;
  actions: MacroAction[];
  keycodeOptions: SelectOption[];
  disabled: boolean;
  onChange: (actions: MacroAction[]) => void;
}

/** 单条宏的动作编辑器：类型 + 键码/毫秒 + 删除；动作列表为空时提示「空宏」。 */
export function MacroEditor({ slot, actions, keycodeOptions, disabled, onChange }: Props) {
  function updateAction(index: number, action: MacroAction): void {
    const next = [...actions];
    next[index] = action;
    onChange(next);
  }

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-2" data-testid="macro-editor">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col">
          <span className="text-sm text-ink">M{slot} 的动作</span>
          <span className="num text-xs text-faint">
            {actions.length} 个动作 · {actions.reduce((sum, action) => sum + actionBytes(action), 0)} 字节
          </span>
        </div>
        <div className="flex items-center gap-1.5">
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            data-testid="macro-add-action"
            onClick={() => {
              onChange([...actions, { kind: "tap", keycode: 0x04 }]);
            }}
          >
            + 动作
          </Button>
          <Button
            size="sm"
            variant="subtle"
            disabled={disabled || actions.length === 0}
            data-testid="macro-clear-slot"
            onClick={() => {
              onChange([]);
            }}
          >
            清空本条
          </Button>
        </div>
      </div>

      <div className="flex max-h-[26vh] min-h-[72px] flex-col gap-1.5 overflow-x-hidden overflow-y-auto pr-1">
        {actions.map((action, index) => (
          <div key={index} className="flex min-w-0 flex-wrap items-center gap-2">
            <span className="num w-5 shrink-0 text-xs text-faint">{index + 1}</span>
            <Select
              value={action.kind}
              options={KIND_OPTIONS}
              ariaLabel={`动作 ${index + 1} 类型`}
              disabled={disabled}
              className="w-24 shrink-0"
              onChange={(value) => {
                if (value === action.kind) {
                  return;
                }
                if (value === "delay") {
                  updateAction(index, { kind: "delay", ms: 50 });
                  return;
                }
                const keycode = action.kind === "delay" ? 0x04 : action.keycode;
                updateAction(index, {
                  kind: value === "down" ? "down" : value === "up" ? "up" : "tap",
                  keycode,
                });
              }}
            />
            {action.kind === "delay" ? (
              <NumberInput
                value={action.ms}
                min={0}
                max={65535}
                suffix="ms"
                aria-label={`动作 ${index + 1} 延迟毫秒`}
                disabled={disabled}
                onChange={(value) => {
                  updateAction(index, { kind: "delay", ms: Math.max(0, Math.round(value)) });
                }}
              />
            ) : (
              <SearchableSelect
                value={String(action.keycode)}
                options={keycodeOptions}
                ariaLabel={`动作 ${index + 1} 键码`}
                disabled={disabled}
                className="min-w-0 flex-1"
                placeholder="搜索键码…"
                onChange={(value) => {
                  updateAction(index, { kind: action.kind, keycode: Number(value) });
                }}
              />
            )}
            <IconButton
              label={`删除动作 ${index + 1}`}
              size="sm"
              disabled={disabled}
              onClick={() => {
                onChange(actions.filter((_, position) => position !== index));
              }}
            >
              <TrashIcon size={14} />
            </IconButton>
          </div>
        ))}
        {actions.length === 0 ? (
          <span className="text-xs text-faint">空宏。加动作后写入，设备上这条宏就是空的。</span>
        ) : null}
      </div>
    </div>
  );
}
