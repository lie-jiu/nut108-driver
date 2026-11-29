import { Badge, Group, ScrollArea, SegmentedControl, Text, TextInput } from "@mantine/core";
import { useMemo, useState } from "react";

import type { KeycodeCategory, KeycodeEntry } from "../api/types";

const CATEGORY_LABEL: Record<KeycodeCategory, string> = {
  special: "特殊",
  basic: "基础",
  extended: "扩展",
  layer: "层",
  macro: "宏",
  custom: "自定义",
};

interface Props {
  keycodes: KeycodeEntry[];
  value: number | null;
  onPick: (raw: number) => void;
  disabled?: boolean;
  height?: number;
}

/** 键码选择器：分类 + 搜索，独立于 3D 拾取。 */
export function KeycodePicker({ keycodes, value, onPick, disabled = false, height = 190 }: Props) {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<"all" | KeycodeCategory>("all");

  const current = useMemo(
    () => keycodes.find((entry) => entry.raw === value)?.name ?? (value === null ? "—" : `0x${value.toString(16).toUpperCase()}`),
    [keycodes, value],
  );

  const filtered = useMemo(() => {
    const needle = query.trim().toUpperCase();
    return keycodes.filter((entry) => {
      if (category !== "all" && entry.category !== category) {
        return false;
      }
      if (!needle) {
        return true;
      }
      return (
        entry.name.toUpperCase().includes(needle) ||
        entry.raw.toString(16).toUpperCase().includes(needle)
      );
    });
  }, [keycodes, query, category]);

  return (
    <div className="picker">
      <Group justify="space-between" mb={6}>
        <Text size="sm">
          当前键码 <Badge variant="light">{current}</Badge>
        </Text>
        <Text size="xs" c="dimmed">
          {filtered.length} 项
        </Text>
      </Group>
      <TextInput
        size="xs"
        placeholder="搜索 KC_A / MO(1) / 0024"
        value={query}
        disabled={disabled}
        onChange={(event) => {
          setQuery(event.currentTarget.value);
        }}
        mb={6}
      />
      <SegmentedControl
        size="xs"
        fullWidth
        value={category}
        disabled={disabled}
        onChange={(next) => {
          setCategory(next as "all" | KeycodeCategory);
        }}
        data={[
          { label: "全部", value: "all" },
          { label: CATEGORY_LABEL.basic, value: "basic" },
          { label: CATEGORY_LABEL.extended, value: "extended" },
          { label: CATEGORY_LABEL.layer, value: "layer" },
          { label: CATEGORY_LABEL.macro, value: "macro" },
          { label: CATEGORY_LABEL.custom, value: "custom" },
        ]}
        mb={6}
      />
      <ScrollArea h={height} type="auto" offsetScrollbars>
        <div className="picker-grid">
          {filtered.map((entry) => (
            <button
              type="button"
              key={`${entry.raw}-${entry.name}`}
              className={entry.raw === value ? "picker-item is-active" : "picker-item"}
              disabled={disabled}
              onClick={() => {
                onPick(entry.raw);
              }}
              title={`0x${entry.raw.toString(16).toUpperCase()}`}
            >
              {entry.name}
            </button>
          ))}
          {filtered.length === 0 ? (
            <Text size="xs" c="dimmed">
              没有匹配的键码
            </Text>
          ) : null}
        </div>
      </ScrollArea>
    </div>
  );
}
