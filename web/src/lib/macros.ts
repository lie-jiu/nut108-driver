import type { MacroAction } from "../api/types";

/** QMK 宏字节：tap/down/up = 3 字节；delay = 前缀 + opcode + 数字 + `|`。 */
export function actionBytes(action: MacroAction): number {
  return action.kind === "delay" ? 2 + String(action.ms).length + 1 : 3;
}

/** 整份宏缓冲的编码长度（不含容量补零）。 */
export function encodedLength(macros: MacroAction[][]): number {
  let total = 0;
  for (const macro of macros) {
    for (const action of macro) {
      total += actionBytes(action);
    }
    total += 1; // 每条宏以 0x00 结尾
  }
  return total;
}
