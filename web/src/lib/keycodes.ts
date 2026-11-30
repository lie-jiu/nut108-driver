import type { KeycodeEntry } from "../api/types";

/**
 * `nut108-via-v3.json` 的 21 个 customKeycodes（shortName），顺序即 QK_KB 编号。
 * raw = 0x7E00 + index。前灯模式 `RL1_MOD`、拾音模式 `MUS_CUT` 都在这一段。
 */
export const VIA_CUSTOM_KEYCODES = [
  "DEV BT1",
  "DEV BT2",
  "DEV BT3",
  "DEV 2.4G",
  "DEV USB",
  "BATQ",
  "LED_TOG",
  "DEB_TOG",
  "KC_TESTW",
  "SYS_CUT",
  "RL_MOD",
  "RL_VAI",
  "RL_VAD",
  "MUS_CUT",
  "MUS_STA",
  "HS_DESK",
  "RL1_MOD",
  "RL1_VAI",
  "NUM_TOG",
  "FREQU_T",
  "BT_TEST",
] as const;

/**
 * 转成 Mantine Select 的选项。
 *
 * 同一个 raw 只保留第一次出现：Mantine 的 Select 对重复 value 会直接抛
 * `Duplicate options are not supported`，而 React 没有错误边界时会卸载整棵树
 * （深色主题下表现为黑屏）。后端 `keycode_catalog` 也会去重，这里是最后一道防线。
 */
export function toKeycodeOptions(
  entries: KeycodeEntry[],
): { value: string; label: string }[] {
  const seen = new Set<number>();
  const options: { value: string; label: string }[] = [];
  for (const entry of entries) {
    if (seen.has(entry.raw)) {
      continue;
    }
    seen.add(entry.raw);
    options.push({ value: String(entry.raw), label: entry.name });
  }
  return options;
}
