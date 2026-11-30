import type { KeycodeEntry } from "../api/types";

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
