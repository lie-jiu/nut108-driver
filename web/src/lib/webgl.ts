/** WebGL 能力探测：整个应用只探一次，避免 StrictMode 下重复建 canvas。 */
let cached: boolean | null = null;

export function hasWebgl(): boolean {
  if (cached !== null) {
    return cached;
  }
  try {
    const canvas = document.createElement("canvas");
    cached = Boolean(canvas.getContext("webgl2") ?? canvas.getContext("webgl"));
  } catch {
    cached = false;
  }
  return cached;
}
