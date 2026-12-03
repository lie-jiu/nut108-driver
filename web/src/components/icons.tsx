/**
 * 小图标集：统一 24 视框、1.7 描边、圆头圆角，和顶栏的设置齿轮同一风格。
 *
 * 项目里不再用「星形 / 键盘」这类 Unicode 字符当图标——不同平台字形差异大，
 * 也无法和描边图标对齐。装饰用途的图标由调用方加 aria-hidden。
 */

interface IconProps {
  size?: number;
}

export function SparkIcon({ size = 16 }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M12 3.2l1.9 5.1 5.1 1.9-5.1 1.9L12 17.2l-1.9-5.1L5 10.2l5.1-1.9z" />
      <path d="M18.5 16.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z" />
    </svg>
  );
}

export function KeyboardIcon({ size = 16 }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <rect x="2.6" y="6" width="18.8" height="12" rx="2.6" />
      <path d="M6.2 9.6h.01M9.6 9.6h.01M13 9.6h.01M16.4 9.6h.01M19 9.6h.01" />
      <path d="M6.2 12.8h.01M9.6 12.8h.01M13 12.8h.01M16.4 12.8h.01M19 12.8h.01" />
      <path d="M8 15.8h8" />
    </svg>
  );
}
