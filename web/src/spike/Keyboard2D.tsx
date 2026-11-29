import { keyColor, type Nut108Layout } from "./layout";

interface Props {
  layout: Nut108Layout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
}

/**
 * 2D 精确编辑视图。
 * WebGL 不可用、性能不足，或用户主动切换时用它，功能不能丢。
 */
export function Keyboard2D({ layout, selected, onSelect }: Props) {
  const unit = 34; // 每个键位单位的像素宽度

  return (
    <div
      className="kb2d"
      style={{
        width: layout.width * unit,
        height: layout.height * unit,
      }}
    >
      {layout.keys.map((key) => (
        <button
          type="button"
          key={key.keyIndex}
          aria-pressed={key.keyIndex === selected}
          aria-label={`键 ${key.keyIndex}，矩阵槽位 ${key.matrixCell}`}
          className={key.keyIndex === selected ? "kb2d-key is-selected" : "kb2d-key"}
          onClick={() => {
            onSelect(key.keyIndex);
          }}
          style={{
            left: key.x * unit,
            top: key.y * unit,
            width: key.w * unit - 3,
            height: key.h * unit - 3,
            background: keyColor(key, layout),
          }}
        />
      ))}
    </div>
  );
}
