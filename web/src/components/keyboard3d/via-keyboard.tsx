/**
 * 3D 键盘渲染层，移植自 the-via/app @ 75a7275（GPL-3.0）。
 *
 * 原实现：src/components/three-fiber/{keyboard-canvas,case,key-group,unit-key/keycap}.tsx。
 * 这里保留几何/材质/CanvasTexture 键帽与挤出外壳（case.tsx 的楔形截面）的思路，
 * 去掉 Redux、路由、WebHID 接线，改为接收本项目的 KeyboardLayout + 颜色/标签回调。
 * 外壳按真机三视图改为银色阳极铝，并在前脸补了 RGB 导光条。
 *
 * 模型 web/public/models/keyboard_components.glb 同样来自 the-via/app（GPL-3.0），
 * 来源与许可见 THIRD_PARTY_NOTICES.md。
 */
import { PresentationControls, useGLTF } from "@react-three/drei";
import { Canvas, useFrame, useThree } from "@react-three/fiber";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import * as THREE from "three";

import { findArrowCluster } from "../../lib/arrowCluster";
import { hasPaintDrag, isEraseDrag, parsePaintDrag, readPaintDrag } from "../../lib/paintDrag";
import { themeOf, type ThemePalette } from "../../lib/theme";
import type { HsColor } from "../../api/types";
import type { KeyboardKey, KeyboardLayout } from "../../store/app";
import { currentLiveFrame, liveLedIndex, liveRgbCss } from "../../store/liveFrame";
import { useWorkspace } from "../../store/workspace";

const MODEL_URL = "/models/keyboard_components.glb";
/**
 * Draco 解码器走本地静态资源（`web/public/draco/`，来自 three 自带的 gltf 版解码器）。
 * drei 默认去 `https://www.gstatic.com/draco/...` 下载，打包版 CSP 禁止外网请求，
 * 结果 GLTFLoader 报「No DRACOLoader instance provided」、3D 直接回退 2D。
 * 这个 GLB 确实是 Draco 压缩的，不能简单关掉解码器。
 */
const DRACO_PATH = "/draco/";

/** 1U = 19.05 mm；GLB 与 VIA 都用这个口径，所以场景直接用毫米。 */
const UNIT = 19.05;
const KEY_GAP = 0.9;
const BEZEL_X = KEY_GAP;
const BEZEL_Y = KEY_GAP;

/** GLB 里实际存在的键帽网格名（宽度以 1/100 U 为单位）。 */
const MESH_NAMES = new Set([
  "K-R1-100",
  "K-R1-200",
  "K-R2-100",
  "K-R2-150",
  "K-R2-BAE",
  "K-R2-ISO",
  "K-R3-100",
  "K-R3-125",
  "K-R3-175",
  "K-R3-225",
  "K-R4-100",
  "K-R4-125",
  "K-R4-150",
  "K-R4-175",
  "K-R4-200",
  "K-R4-225",
  "K-R4-275",
  "K-R4C-100",
  "K-R4C-125",
  "K-R4C-200",
  "K-R4C-225",
  "K-R4C-275",
  "K-R4C-300",
  "K-R4C-600",
  "K-R4C-625",
  "K-R4C-650",
  "K-R4C-700",
  "K-R4V-200",
]);

function profilesFor(rows: number): number[] {
  switch (rows) {
    case 7:
      return [1, 1, 1, 2, 3, 4, 4];
    case 6:
      return [1, 1, 2, 3, 4, 4];
    case 5:
      return [1, 2, 3, 4, 4];
    default:
      return Array.from({ length: rows }, (_, index) => Math.min(4, index + 1));
  }
}

function meshNameFor(key: KeyboardKey, profile: number, isLastRow: boolean): string {
  const w = Math.round(key.w * 100);
  if (key.h > 1 && key.w === 1) {
    return "K-R4V-200";
  }
  if (isLastRow && key.w >= 2) {
    const wide = `K-R4C-${w}`;
    return MESH_NAMES.has(wide) ? wide : "K-R4C-100";
  }
  const candidate = `K-R${profile}-${w}`;
  if (MESH_NAMES.has(candidate)) {
    return candidate;
  }
  const row4 = `K-R4-${w}`;
  if (MESH_NAMES.has(row4)) {
    return row4;
  }
  const row4c = `K-R4C-${w}`;
  if (MESH_NAMES.has(row4c)) {
    return row4c;
  }
  return "K-R4-100";
}

interface RowInfo {
  profileOf: (key: KeyboardKey) => number;
  isLastRow: (key: KeyboardKey) => boolean;
}

function buildRows(keys: KeyboardKey[]): RowInfo {
  const ys = [...new Set(keys.map((key) => Math.round(key.y * 100) / 100))].sort(
    (a, b) => a - b,
  );
  const profiles = profilesFor(ys.length);
  const maxY = ys[ys.length - 1] ?? 0;
  const indexOf = new Map(ys.map((y, index) => [y, index]));
  return {
    profileOf: (key) => profiles[indexOf.get(Math.round(key.y * 100) / 100) ?? 0] ?? 4,
    isLastRow: (key) => Math.round(key.y * 100) / 100 >= maxY - 0.01,
  };
}

/** 复用同一个 Color 探针：键帽重算与每帧渲染都会调，别每次都 new。 */
const CONTRAST_PROBE = new THREE.Color();

function contrastText(hsl: [number, number, number]): string {
  CONTRAST_PROBE.setHSL(hsl[0], hsl[1], hsl[2]);
  const luminance =
    0.2126 * CONTRAST_PROBE.r + 0.7152 * CONTRAST_PROBE.g + 0.0722 * CONTRAST_PROBE.b;
  return luminance > 0.6 ? "#141414" : "#f4f4f2";
}

// 每颗键帽一张 CanvasTexture：512²×109 ≈ 100MB+ 显存。降到 256² 省约 75%，
// 键帽标签在屏幕上很小，256px 足够清晰；字号按同一比例缩放保持视觉一致。
const KEYCAP_TEXTURE_SIZE = 256;
const KEYCAP_BASE_FONT_PX = 75;
const KEYCAP_REF_TEXTURE_SIZE = 512;
const KEYCAP_FONT =
  'bold {size}px "Fira Sans", "Segoe UI", "Microsoft YaHei", sans-serif';

/**
 * 按 VIA 的 UV 口径把键帽顶面画到纹理左下角。
 * 常量与 rect 计算来自 the-via/app 的 keycap.tsx / update-uv-maps.ts（GPL-3.0）。
 */
function paintKeycap(
  label: string,
  background: string,
  foreground: string,
  textureWidth: number,
  textureHeight: number,
): THREE.CanvasTexture {
  const size = KEYCAP_TEXTURE_SIZE;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (context) {
    context.fillStyle = background;
    context.fillRect(0, 0, size, size);

    const size1u = 1 / 2.6;
    const unitScale = 19.05;
    const gap = (0.445 / unitScale) * size1u;
    const keycapWidth = Math.min(2.75, textureWidth);
    const keycapHeight = Math.min(2.75, textureHeight);
    const keycapRect = {
      bl: { x: gap, y: gap },
      tr: { x: keycapWidth * size1u - gap, y: keycapHeight * size1u - gap },
    };
    const faceRect = {
      bl: { x: keycapRect.bl.x + 0.07, y: keycapRect.bl.y + 0.08 },
      tr: { x: keycapRect.tr.x - 0.07, y: keycapRect.tr.y - 0.0146 },
    };

    context.beginPath();
    context.rect(
      faceRect.bl.x * size,
      (1 - faceRect.tr.y) * size,
      (faceRect.tr.x - faceRect.bl.x) * size,
      (faceRect.tr.y - faceRect.bl.y) * size,
    );
    context.clip();

    context.fillStyle = foreground;
    context.textAlign = "left";
    context.textBaseline = "alphabetic";

    let fontSize = Math.round(
      (KEYCAP_BASE_FONT_PX * size) / KEYCAP_REF_TEXTURE_SIZE,
    );
    context.font = KEYCAP_FONT.replace("{size}", String(fontSize));
    const maxWidth = (faceRect.tr.x - faceRect.bl.x - 0.02) * size;
    const measured = context.measureText(label).width;
    if (measured > maxWidth && measured > 0) {
      fontSize = Math.max(
        Math.round((18 * size) / KEYCAP_REF_TEXTURE_SIZE),
        Math.floor((fontSize * maxWidth) / measured),
      );
      context.font = KEYCAP_FONT.replace("{size}", String(fontSize));
    }
    const fontHeightTU = (0.75 * fontSize) / size;
    context.fillText(
      label,
      (faceRect.bl.x + 0.01) * size,
      (1 - (faceRect.tr.y - fontHeightTU - 0.02)) * size,
    );
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  texture.needsUpdate = true;
  return texture;
}

/**
 * VIA 的 GLB 没有可用 UV，原实现运行时按顶点位置重算并居中几何。
 * 这里做同样的事；同一几何只处理一次。
 */
function prepareKeycapGeometry(geometry: THREE.BufferGeometry): void {
  if (geometry.userData.nut108Prepared) {
    return;
  }
  geometry.computeBoundingBox();
  const box = geometry.boundingBox;
  const position = geometry.getAttribute("position");
  if (!box || !position) {
    return;
  }
  const size1u = 1 / 2.6;
  const unitScale = 19.05;
  const offsetToCorner = 0.445;
  const uv = new Float32Array(position.count * 2);
  for (let i = 0; i < position.count; i += 1) {
    uv[2 * i] =
      (size1u * (position.getX(i) - box.min.x + offsetToCorner)) / unitScale;
    uv[2 * i + 1] =
      (size1u * (position.getY(i) - box.min.y + offsetToCorner)) / unitScale;
  }
  geometry.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
  geometry.center();
  geometry.userData.nut108Prepared = true;
}

interface Tone {
  background: string;
  foreground: string;
  metal?: boolean;
}

interface KeycapProps {
  geometry: THREE.BufferGeometry;
  center: [number, number, number];
  desired: [number, number];
  textureWidth: number;
  textureHeight: number;
  label: string;
  tone: Tone;
  marked: boolean;
  selected: boolean;
  /** 选中态的发光色，跟随主题的 --selection。 */
  selectionColor: string;
  reducedMotion: boolean;
  meshName: string;
  onSelect: () => void;
}

function Keycap({
  geometry,
  center,
  desired,
  textureWidth,
  textureHeight,
  label,
  tone,
  marked,
  selected,
  selectionColor,
  reducedMotion,
  meshName,
  onSelect,
}: KeycapProps) {
  const mesh = useRef<THREE.Mesh>(null);
  const [hovered, setHovered] = useState(false);
  const texture = useMemo(
    () => paintKeycap(label, tone.background, tone.foreground, textureWidth, textureHeight),
    [label, tone.background, tone.foreground, textureWidth, textureHeight],
  );
  useEffect(() => () => texture.dispose(), [texture]);

  const box = useMemo(() => {
    prepareKeycapGeometry(geometry);
    geometry.computeBoundingBox();
    return geometry.boundingBox ?? new THREE.Box3();
  }, [geometry]);
  const width = Math.max(box.max.x - box.min.x, 0.001);
  const height = Math.max(box.max.y - box.min.y, 0.001);
  const scale: [number, number, number] = [desired[0] / width, desired[1] / height, 1];

  useFrame(() => {
    const target = selected ? 2.4 : hovered ? 0.9 : 0;
    if (mesh.current) {
      // reduced-motion 下直接就位，不做逐帧插值动效
      mesh.current.position.z = reducedMotion
        ? target
        : mesh.current.position.z + (target - mesh.current.position.z) * 0.25;
    }
  });

  // 选中靠「抬升 + 主题色微光」双信号，光别盖住键帽上的字符；
  // 涂色草稿的标记保持中性灰，不抢选中。
  const emissive = selected ? selectionColor : marked ? "#a2a2a2" : "#808080";
  const emissiveIntensity = selected ? 0.16 : marked ? 0.3 : 0.26;

  return (
    <mesh
      ref={mesh}
      name={meshName}
      geometry={geometry}
      position={[center[0], center[1], center[2]]}
      scale={scale}
      castShadow
      receiveShadow
      onClick={(event) => {
        event.stopPropagation();
        onSelect();
      }}
      onPointerOver={(event) => {
        event.stopPropagation();
        setHovered(true);
      }}
      onPointerOut={() => {
        setHovered(false);
      }}
    >
      {tone.metal ? (
        <meshPhongMaterial
          map={texture}
          color="#d8d5cd"
          shininess={120}
          specular="#ffffff"
          emissive={emissive}
          emissiveIntensity={emissiveIntensity}
        />
      ) : (
        <meshPhongMaterial
          map={texture}
          color="#ffffff"
          shininess={30}
          specular="#1c1e22"
          emissive={emissive}
          emissiveIntensity={emissiveIntensity}
        />
      )}
    </mesh>
  );
}

/**
 * 前脸导光条的一段。
 *
 * 真机每段有 5–6 颗灯珠（21 颗锚点 + 99 颗镜像从灯共 120 颗灯珠，被导光条
 * 均光成 4 段），所以段内是**按锚点等宽的色块**，不是一整条平滑渐变 ——
 * 一呼百应/跑马这类效果要能看出灯珠一格一格推进。
 *
 * 纹理的竖轴（v）才是灯条长度：box 的 ±y 面 u 沿 6 mm 高度、v 沿灯条宽度，
 * 早先按横轴画渐变，颜色全挤在 6 mm 高度里，正面看就是 4 个纯色段。
 */
function paintLightBar(canvas: HTMLCanvasElement, colors: string[], fallback: string[]): void {
  const context = canvas.getContext("2d");
  if (!context) {
    return;
  }
  const stops = colors.length ? colors : fallback;
  const { width, height } = canvas;
  context.clearRect(0, 0, width, height);
  if (stops.length === 1) {
    context.fillStyle = stops[0] ?? "#000000";
    context.fillRect(0, 0, width, height);
    return;
  }
  // 每颗锚点占等高一格。格间只做 1–2 px 羽化：真机导光条会把灯珠边缘揉开
  // 一点，但不会把 5–6 颗灯珠糊成一条连续渐变。
  const step = height / stops.length;
  const feather = Math.max(1, Math.round(step * 0.06));
  stops.forEach((color, index) => {
    const top = Math.round(index * step);
    const bottom = Math.round((index + 1) * step);
    context.fillStyle = color;
    context.fillRect(0, top, width, Math.max(1, bottom - top));
    const previous = stops[index - 1];
    if (index > 0 && previous) {
      const blend = context.createLinearGradient(0, top - feather, 0, top + feather);
      blend.addColorStop(0, previous);
      blend.addColorStop(1, color);
      context.fillStyle = blend;
      context.fillRect(0, top - feather, width, feather * 2);
    }
  });
}

function makeLightBarTexture(colors: string[], fallback: string[]): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  // 竖条：宽度只要够采样，长度方向给足像素让 5–6 格色块边界清楚。
  canvas.width = 8;
  canvas.height = 256;
  paintLightBar(canvas, colors, fallback);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.wrapS = THREE.ClampToEdgeWrapping;
  texture.wrapT = THREE.ClampToEdgeWrapping;
  texture.needsUpdate = true;
  return texture;
}

/**
 * 21 个锚点（cell 126–146）均分给 4 段灯条。
 * 真机四段不是简单等分：断点约在 23%/46%/70%。这里按该比例切锚点索引。
 */
const BAR_SEGMENT_BOUNDS: ReadonlyArray<readonly [number, number]> = [
  [0, 5],
  [5, 10],
  [10, 15],
  [15, 21],
] as const;

/** 四段宽度占可用灯条长度的比例，对应真机断点 23%/46%/70%。 */
const BAR_SEGMENT_WIDTHS = [0.23, 0.23, 0.24, 0.3] as const;

/**
 * 方向键区的装饰灯。真机在方向键上方那块深色面板的「上、左、下」三边
 * 埋了一段「⊐」形导光条（右侧朝数字键盘方向开口）。
 *
 * 上沿不是一条直线：NUT108 铭牌压在面板上沿，导光条从铭牌左端沉下去、
 * 贴着铭牌下沿横着走、到铭牌右端再抬回面板上沿，于是上沿中间凹进一块。
 *
 * 尺寸全部按方向键组反推（1U = 19.05 mm，对照真机照片量取）：
 * - 上沿在键区上方 0.62U，铭牌下沿比它低 0.26U，铭牌宽 1.38U；
 * - 左段塞在主键区（x=15.0 收边）与左箭头键之间那条 0.25U 的缝里；
 * - 下段与左/下/右箭头那一排的上沿平齐，右端顶到数字键盘左边。
 */
const ARROW_LIGHT_BAND = 0.09;
/** 中心线转角半径；真机是小圆角，不是直角。 */
const ARROW_LIGHT_RADIUS = 0.12;
/** 没有 RGB 数据时（改键页/宏页）用真机的青色，和照片一致。 */
const ARROW_LIGHT_FALLBACK = "#3ad9ef";
/**
 * 灯条贴在外壳顶面上方 0.15 mm（看上去仍是嵌进壳面的一条平灯，不做凸起）。
 *
 * 外壳顶面不是截面里的 TOP=-5：挤出时 bevelSize 2.4 会把轮廓整体往外撑，
 * 实际最高点在 -5 + 2.4 = -2.6（顺带一提，深色内胆顶面 -4.0 整块埋在外壳里，
 * 根本看不见）。0.15 mm 足够躲开 24 位深度缓冲在这个机位上的精度（约 0.03 mm），
 * 之前试过 -3.92 那种「贴着内胆」的坐标，整条埋在壳体里，怎么调都看不见。
 */
const ARROW_LIGHT_Z = -2.45;
/** 方形装饰灯网格名：点按拾取用。 */
const ARROW_LIGHT_MESH_NAME = "nut-arrow-light";
/**
 * 装饰灯特写焦点：放在 C 形灯条 + 方灯的整体中心，而不是方灯本身。
 * 只聚焦方灯会把左侧灯条挤出画面，看起来像被裁掉/挡住。
 */
const ARROW_LIGHT_FOCUS_NAME = "nut-arrow-light-focus";
/** 右侧浮层宽度（约 318px + 边距）：聚焦时把特写向左让出这块区域。 */
const FOCUS_SIDE_PANEL_PX = 340;
/** 本体 + 两层光晕：宽度倍数、透明度、相对本体平面的抬升。 */
const ARROW_LIGHT_LAYERS: ReadonlyArray<{
  band: number;
  opacity: number;
  lift: number;
}> = [
  { band: ARROW_LIGHT_BAND, opacity: 1, lift: 0 },
  // 光晕别铺太宽：绕铭牌那道凹口只有 0.26U 深，晕到 3 倍带宽以上，
  // 上下两段就会糊成一条，凹口看不出来了
  { band: ARROW_LIGHT_BAND * 1.6, opacity: 0.24, lift: 0.1 },
  { band: ARROW_LIGHT_BAND * 2.6, opacity: 0.07, lift: 0.2 },
];

/** 桌面接触阴影：径向渐变，边缘完全透明。 */
function makeShadowTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 512;
  canvas.height = 256;
  const context = canvas.getContext("2d");
  if (context) {
    const gradient = context.createRadialGradient(256, 128, 20, 256, 128, 250);
    gradient.addColorStop(0, "rgba(0, 0, 0, 0.55)");
    gradient.addColorStop(0.55, "rgba(0, 0, 0, 0.32)");
    gradient.addColorStop(1, "rgba(0, 0, 0, 0)");
    context.fillStyle = gradient;
    context.fillRect(0, 0, canvas.width, canvas.height);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.needsUpdate = true;
  return texture;
}

/** 平面上的一个点（Shape 空间或布局空间，看调用处）。 */
interface PathPoint {
  x: number;
  y: number;
}

/**
 * 导光条中心线（布局 U，y 向下），返回两段：
 *
 * 1. 主段：上沿右端 → 铭牌右端 → 铭牌下沿右端 → 铭牌下沿左端 → 铭牌左端
 *    → 面板左上角 → 左下角 → 下段（走到上箭头键左边为止）。中间那四处折返
 *    就是绕铭牌的那道凹槽。
 * 2. 下段右半：从上箭头键右边一直走到数字键盘左沿。
 *
 * 下段被上箭头键的键帽框截成两段——真机上灯条从上箭头键底下穿过，键帽把
 * 中间那一截挡掉了，所以两段各自平头收口，中间留出键帽的宽度。
 */
function arrowLightPaths(keys: KeyboardKey[]): PathPoint[][] | null {
  const cluster = findArrowCluster(keys);
  if (!cluster) {
    return null;
  }
  const top = cluster.top - 0.62;
  const badge = cluster.top - 0.36;
  const badgeLeft = cluster.left + 0.3;
  const badgeRight = cluster.left + 1.68;
  const left = cluster.left - 0.06;
  const bottom = cluster.top + 1 - 0.03;
  // 断口取上箭头键的 1U 占位，两侧再各让 0.06U，免得灯条贴到键帽侧壁上
  const gapLeft = cluster.left + 1 - 0.06;
  const gapRight = cluster.left + 2 + 0.06;
  return [
    [
      { x: cluster.upRight - 0.21, y: top },
      { x: badgeRight, y: top },
      { x: badgeRight, y: badge },
      { x: badgeLeft, y: badge },
      { x: badgeLeft, y: top },
      { x: left, y: top },
      { x: left, y: bottom },
      { x: gapLeft, y: bottom },
    ],
    [
      { x: gapRight, y: bottom },
      { x: cluster.right + 0.07, y: bottom },
    ],
  ];
}

/**
 * 折线倒圆角，并沿圆弧采样成点列（直线段只留端点，拐角处加密）。
 *
 * 切线长按「两侧段长的一半」夹一次：绕铭牌那几段很短，不夹的话圆角会把
 * 相邻两段吃穿，偏移出来的轮廓会自己咬自己。
 */
function filletPath(points: PathPoint[], radius: number, step: number): PathPoint[] {
  const first = points[0];
  if (!first) {
    return [];
  }
  const result: PathPoint[] = [first];
  for (let index = 1; index < points.length - 1; index += 1) {
    const prev = points[index - 1];
    const corner = points[index];
    const next = points[index + 1];
    if (!prev || !corner || !next) {
      continue;
    }
    const inLength = Math.hypot(corner.x - prev.x, corner.y - prev.y);
    const outLength = Math.hypot(next.x - corner.x, next.y - corner.y);
    if (inLength < 1e-6 || outLength < 1e-6) {
      result.push(corner);
      continue;
    }
    const inDir = { x: (corner.x - prev.x) / inLength, y: (corner.y - prev.y) / inLength };
    const outDir = { x: (next.x - corner.x) / outLength, y: (next.y - corner.y) / outLength };
    const turn = Math.atan2(
      inDir.x * outDir.y - inDir.y * outDir.x,
      Math.max(-1, Math.min(1, inDir.x * outDir.x + inDir.y * outDir.y)),
    );
    if (Math.abs(turn) < 1e-3) {
      result.push(corner);
      continue;
    }
    const tangent = Math.min(
      radius * Math.tan(Math.abs(turn) / 2),
      inLength / 2,
      outLength / 2,
    );
    const arcRadius = tangent / Math.tan(Math.abs(turn) / 2);
    const start = { x: corner.x - inDir.x * tangent, y: corner.y - inDir.y * tangent };
    const sign = turn > 0 ? 1 : -1;
    const center = {
      x: start.x - sign * inDir.y * arcRadius,
      y: start.y + sign * inDir.x * arcRadius,
    };
    const startAngle = Math.atan2(start.y - center.y, start.x - center.x);
    const segments = Math.max(2, Math.ceil(Math.abs(turn) / (step / arcRadius)));
    for (let stepIndex = 0; stepIndex <= segments; stepIndex += 1) {
      const angle = startAngle + (turn * stepIndex) / segments;
      result.push({
        x: center.x + Math.cos(angle) * arcRadius,
        y: center.y + Math.sin(angle) * arcRadius,
      });
    }
  }
  const last = points[points.length - 1];
  if (last) {
    result.push(last);
  }
  return result;
}

/**
 * 把中心线按 ±half 向两侧偏移，围成一条有宽度的闭合带。
 * 两端是平头（首末点的法线方向），正好对上真机灯条的收口。
 */
function bandShape(path: PathPoint[], half: number): THREE.Shape {
  const left: PathPoint[] = [];
  const right: PathPoint[] = [];
  path.forEach((point, index) => {
    const prev = path[index - 1] ?? point;
    const next = path[index + 1] ?? point;
    const dx = next.x - prev.x;
    const dy = next.y - prev.y;
    const length = Math.hypot(dx, dy) || 1;
    const nx = -dy / length;
    const ny = dx / length;
    left.push({ x: point.x + nx * half, y: point.y + ny * half });
    right.push({ x: point.x - nx * half, y: point.y - ny * half });
  });
  const outline = [...left, ...[...right].reverse()].map(
    (point) => new THREE.Vector2(point.x, point.y),
  );
  // 中心线走向决定轮廓是顺时针还是逆时针；逆时针才能让正面朝 +Z（从上往下看）。
  let signedArea = 0;
  outline.forEach((point, index) => {
    const next = outline[(index + 1) % outline.length] ?? point;
    signedArea += point.x * next.y - next.x * point.y;
  });
  return new THREE.Shape(signedArea < 0 ? outline.reverse() : outline);
}

/** 布局 U（y 向下）→ Shape 空间（y 向上）。 */
function toShapeSpace(path: PathPoint[]): PathPoint[] {
  return path.map((point) => ({ x: point.x, y: -point.y }));
}

/** 按 U 建模的导光条截面：中心线倒圆角 → 两侧偏移成带 → 交给挤出/贴面几何用。 */
function arrowLightShape(path: PathPoint[], band: number, radius: number): THREE.Shape {
  return bandShape(
    filletPath(toShapeSpace(path), radius, Math.max(band / 3, 0.02)),
    band / 2,
  );
}

interface ArrowLightProps {
  keys: KeyboardKey[];
  /** 机身尺寸（mm），用来把布局 U 坐标换算到板面中心坐标系。 */
  width: number;
  height: number;
  color: string;
}

/**
 * `hsl(353 78% 58%)` 是 CSS 写法，three 的 Color 只认逗号分隔的 hsl()，
 * 直接喂进去会解析失败、退回白色（灯条整条发白）。这里自己转成 Color。
 */
const CSS_HSL = /^hsla?\(\s*([\d.]+)\s+([\d.]+)%\s+([\d.]+)%/i;

function toThreeColor(css: string): THREE.Color {
  const match = CSS_HSL.exec(css.trim());
  if (!match) {
    return new THREE.Color(css);
  }
  return new THREE.Color().setHSL(
    Number(match[1]) / 360,
    Number(match[2]) / 100,
    Number(match[3]) / 100,
  );
}

/**
 * 方向键区装饰灯：导光条本体 + 两层加法混合光晕。
 *
 * 和键帽同一套坐标（板面 XY，z 朝上），所以直接挂在 Board 组里，
 * 不用管外壳那套「挤出截面」的旋转。Shape 按 U 建模，靠 group 的 scale
 * 一次缩放到 mm。
 *
 * 灯条是平贴在外壳顶面上的一条面片（见 ARROW_LIGHT_Z），不做凸起；
 * 中心线有两段（下段被上箭头键截断），每段单独出一份几何。
 */
function ArrowAreaLight({ keys, width, height, color }: ArrowLightProps) {
  const paths = useMemo(() => arrowLightPaths(keys), [keys]);
  const lightColor = useMemo(() => toThreeColor(color), [color]);

  const layers = useMemo(() => {
    if (!paths) {
      return null;
    }
    return ARROW_LIGHT_LAYERS.map((layer) => ({
      layer,
      geometries: paths.map(
        (path) =>
          new THREE.ShapeGeometry(arrowLightShape(path, layer.band, ARROW_LIGHT_RADIUS)),
      ),
    }));
  }, [paths]);

  useEffect(
    () => () => {
      for (const item of layers ?? []) {
        for (const geometry of item.geometries) {
          geometry.dispose();
        }
      }
    },
    [layers],
  );

  if (!layers) {
    return null;
  }

  return (
    <group position={[-width / 2, height / 2, ARROW_LIGHT_Z]} scale={[UNIT, UNIT, 1]}>
      {layers.map(({ layer, geometries }, layerIndex) =>
        geometries.map((geometry, pieceIndex) => {
          const glow = layer.opacity < 1;
          return (
            <mesh
              key={`${layer.band}-${pieceIndex}`}
              geometry={geometry}
              position={[0, 0, layer.lift]}
              renderOrder={2 + layerIndex}
            >
              <meshBasicMaterial
                color={lightColor}
                toneMapped={false}
                side={THREE.DoubleSide}
                transparent={glow}
                opacity={layer.opacity}
                depthWrite={!glow}
                blending={glow ? THREE.AdditiveBlending : THREE.NormalBlending}
              />
            </mesh>
          );
        }),
      )}
    </group>
  );
}

/**
 * 方向键面板右上角的方形装饰灯。真机是一块金色方牌：中间一个深底圆盘，
 * 盘里是点阵排布的小灯；四角各一块扇形灯；盘外压着六角星形的暗金细线。
 *
 * 边长按面板宽度反推：面板（左段 15.19U → 右端 18.32U）在照片上占 3.13U，
 * 方牌约占其 1/5，取 0.58U ≈ 11 mm；右沿与面板右沿对齐，顶边在面板上沿下 0.5U。
 */
const SQUARE_LIGHT_SIZE = 0.55;

function arrowSquareLightRect(
  keys: KeyboardKey[],
): { x: number; y: number; size: number } | null {
  const cluster = findArrowCluster(keys);
  if (!cluster) {
    return null;
  }
  const size = SQUARE_LIGHT_SIZE;
  return {
    x: cluster.right + 0.07 - size,
    y: cluster.top - 0.5,
    size,
  };
}

/** 方牌的贴图：金色底 + 暗金星形线 + 四角扇形 + 中央点阵圆，亮的部分用灯色。 */
function makeSquareLightTexture(color: string): THREE.CanvasTexture {
  const size = 256;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (context) {
    const center = size / 2;

    // 金色方牌
    const gold = context.createLinearGradient(0, 0, size, size);
    gold.addColorStop(0, "#c6ae76");
    gold.addColorStop(0.45, "#e3d5a8");
    gold.addColorStop(1, "#b39a63");
    context.beginPath();
    context.roundRect(4, 4, size - 8, size - 8, 26);
    context.fillStyle = gold;
    context.fill();
    context.strokeStyle = "rgba(74, 58, 26, 0.65)";
    context.lineWidth = 3;
    context.stroke();

    // 四角扇形灯
    context.fillStyle = color;
    const wedge = size * 0.27;
    const corners: ReadonlyArray<readonly [number, number, number]> = [
      [10, 10, 0],
      [size - 10, 10, Math.PI / 2],
      [size - 10, size - 10, Math.PI],
      [10, size - 10, -Math.PI / 2],
    ];
    for (const [cx, cy, start] of corners) {
      context.beginPath();
      context.moveTo(cx, cy);
      context.arc(cx, cy, wedge, start, start + Math.PI / 2);
      context.closePath();
      context.fill();
    }

    // 六角星暗线
    context.strokeStyle = "rgba(84, 66, 30, 0.5)";
    context.lineWidth = size * 0.011;
    for (const rotation of [0, Math.PI / 3]) {
      context.beginPath();
      for (let corner = 0; corner < 3; corner += 1) {
        const angle = rotation + (corner * 2 * Math.PI) / 3 - Math.PI / 2;
        const px = center + Math.cos(angle) * size * 0.4;
        const py = center + Math.sin(angle) * size * 0.4;
        if (corner === 0) {
          context.moveTo(px, py);
        } else {
          context.lineTo(px, py);
        }
      }
      context.closePath();
      context.stroke();
    }

    // 中央点阵圆
    context.beginPath();
    context.arc(center, center, size * 0.245, 0, Math.PI * 2);
    context.fillStyle = "#0c2b33";
    context.fill();
    context.fillStyle = color;
    const step = size * 0.055;
    const dotRadius = size * 0.0185;
    for (let row = -4; row <= 4; row += 1) {
      for (let column = -4; column <= 4; column += 1) {
        const px = center + column * step;
        const py = center + row * step;
        if (Math.hypot(px - center, py - center) > size * 0.235) {
          continue;
        }
        context.beginPath();
        context.arc(px, py, dotRadius, 0, Math.PI * 2);
        context.fill();
      }
    }
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  texture.needsUpdate = true;
  return texture;
}

/**
 * 装饰灯特写焦点标记：放在 C 形灯条 + 方灯的整体中心。
 *
 * 相机只看方灯时，左侧那段 C 形灯条会被相机视野裁掉；把焦点移到整组灯的中心，
 * 并适当拉远取景，才能一次看全灯条与方灯。
 */
function ArrowLightFocusMarker({
  keys,
  width,
  height,
}: Pick<ArrowLightProps, "keys" | "width" | "height">) {
  const cluster = useMemo(() => findArrowCluster(keys), [keys]);
  if (!cluster) {
    return null;
  }
  const left = cluster.left - 0.06;
  const right = cluster.right + 0.07;
  const top = cluster.top - 0.62;
  const bottom = cluster.top + 0.97;
  const centerX = ((left + right) / 2) * UNIT - width / 2;
  const centerY = height / 2 - ((top + bottom) / 2) * UNIT;
  return (
    <object3D
      name={ARROW_LIGHT_FOCUS_NAME}
      position={[centerX, centerY, ARROW_LIGHT_Z]}
    />
  );
}

/** 方形装饰灯：一张贴图平面，贴在面板右上角；可点开独立装饰灯浮层。 */
function ArrowSquareLight({
  keys,
  width,
  height,
  color,
  onClick,
}: ArrowLightProps & { onClick?: () => void }) {
  const rect = useMemo(() => arrowSquareLightRect(keys), [keys]);
  const texture = useMemo(
    () => (rect ? makeSquareLightTexture(color) : null),
    [rect, color],
  );
  useEffect(() => () => texture?.dispose(), [texture]);

  if (!rect || !texture) {
    return null;
  }

  const centerX = (rect.x + rect.size / 2) * UNIT - width / 2;
  const centerY = height / 2 - (rect.y + rect.size / 2) * UNIT;
  return (
    <mesh
      name={ARROW_LIGHT_MESH_NAME}
      position={[centerX, centerY, ARROW_LIGHT_Z + 0.01]}
      renderOrder={6}
      onClick={(event) => {
        if (!onClick) {
          return;
        }
        event.stopPropagation();
        onClick();
      }}
      onPointerOver={(event) => {
        if (onClick) {
          event.stopPropagation();
          document.body.style.cursor = "pointer";
        }
      }}
      onPointerOut={() => {
        document.body.style.cursor = "";
      }}
    >
      <planeGeometry args={[rect.size * UNIT, rect.size * UNIT]} />
      <meshBasicMaterial map={texture} toneMapped={false} transparent />
    </mesh>
  );
}

/** 键帽下方漫反射用的径向渐变贴图（白色 + alpha，颜色由 instanceColor 给）。 */
function makeKeyGlowTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 128;
  canvas.height = 128;
  const context = canvas.getContext("2d");
  if (context) {
    const gradient = context.createRadialGradient(64, 64, 2, 64, 64, 63);
    gradient.addColorStop(0, "rgba(255,255,255,0.95)");
    gradient.addColorStop(0.35, "rgba(255,255,255,0.62)");
    gradient.addColorStop(0.75, "rgba(255,255,255,0.16)");
    gradient.addColorStop(1, "rgba(255,255,255,0)");
    context.fillStyle = gradient;
    context.fillRect(0, 0, 128, 128);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

interface KeyGlowProps {
  keys: KeyboardKey[];
  width: number;
  height: number;
}

/**
 * 109 片 instanced 光晕：键帽下方的漫反射，不碰键帽贴图。
 *
 * 每帧只写 instanceColor buffer（不 setState、不重建 canvas），所以 30 fps
 * 下键帽纹理仍是静止的，GPU 只多一次 instanced draw call。
 */
function KeyGlow({ keys, width, height }: KeyGlowProps) {
  const mesh = useRef<THREE.InstancedMesh>(null);
  const texture = useMemo(() => makeKeyGlowTexture(), []);
  const scratch = useMemo(() => new THREE.Color(), []);
  const smoothedColors = useRef(new Float32Array(109 * 3));
  useEffect(() => () => texture.dispose(), [texture]);

  const items = useMemo(
    () =>
      keys
        .map((key) => ({
          keyIndex: key.keyIndex,
          // Esc 的物理灯 10 是孤儿灯，不在 130 颗逻辑灯里；固件把它镜像到逻辑灯 0
          // （`~` 键），所以预览读 0 号灯就是真机上 Esc 的颜色，不需要逐帧猜。
          sourceIndex: liveLedIndex(key.keyIndex, key.logicalLed),
          x: (key.x + key.w / 2) * UNIT - width / 2,
          y: -((key.y + key.h / 2) * UNIT - height / 2),
          w: Math.max(key.w * UNIT * 1.2, 8),
          h: Math.max(key.h * UNIT * 1.2, 8),
        })),
    [keys, width, height],
  );

  /** 去重后的光源灯号；Esc 和 0 号灯同源，lerp 只做一次。 */
  const sources = useMemo(
    () => Array.from(new Set(items.map((item) => item.sourceIndex))),
    [items],
  );

  useLayoutEffect(() => {
    const instance = mesh.current;
    if (!instance) {
      return;
    }
    const dummy = new THREE.Object3D();
    for (const [index, item] of items.entries()) {
      dummy.position.set(item.x, item.y, 0);
      dummy.scale.set(item.w, item.h, 1);
      dummy.updateMatrix();
      instance.setMatrixAt(index, dummy.matrix);
    }
    instance.count = items.length;
    instance.instanceMatrix.needsUpdate = true;
  }, [items]);

  useFrame((_, delta) => {
    const instance = mesh.current;
    if (!instance) {
      return;
    }
    const frame = currentLiveFrame();
    const mix = 1 - Math.exp(-delta * 18);
    const gain = useWorkspace.getState().previewGain;
    const smoothed = smoothedColors.current;
    // 先按「唯一光源」lerp 一次：Esc 与 0 号灯同源，同一格不能一帧插值两遍，
    // 否则那颗键（以及 Esc）会比别的键收敛得快，暗到亮时看着像提前点亮。
    for (const source of sources) {
      const base = source * 3;
      // 回读 USB 约 30 Hz（2.4G 1 Hz），仍逐帧 lerp：帧间隔抖动时不跳色。
      const currentRed = smoothed[base] ?? 0;
      const currentGreen = smoothed[base + 1] ?? 0;
      const currentBlue = smoothed[base + 2] ?? 0;
      smoothed[base] = currentRed + ((frame?.colors[base] ?? 0) - currentRed) * mix;
      smoothed[base + 1] =
        currentGreen + ((frame?.colors[base + 1] ?? 0) - currentGreen) * mix;
      smoothed[base + 2] =
        currentBlue + ((frame?.colors[base + 2] ?? 0) - currentBlue) * mix;
    }
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index];
      if (!item) {
        continue;
      }
      const base = item.sourceIndex * 3;
      const red = smoothed[base] ?? 0;
      const green = smoothed[base + 1] ?? 0;
      const blue = smoothed[base + 2] ?? 0;
      // 真机暗效果下锚点只有 ~11/255，直接按线性值画等于全黑。
      // gamma 0.45 只提亮预览；全黑仍乘 0，不会把 109 片 overdraw 成灰底。
      const boostedRed = Math.min(1, Math.pow(red / 255, 0.45) * gain);
      const boostedGreen = Math.min(1, Math.pow(green / 255, 0.45) * gain);
      const boostedBlue = Math.min(1, Math.pow(blue / 255, 0.45) * gain);
      const level = Math.max(boostedRed, boostedGreen, boostedBlue);
      scratch.setRGB(boostedRed, boostedGreen, boostedBlue);
      scratch.multiplyScalar(level > 0.004 ? 0.3 + 0.55 * level : 0);
      instance.setColorAt(index, scratch);
    }
    if (instance.instanceColor) {
      instance.instanceColor.needsUpdate = true;
    }
  });

  return (
    <instancedMesh
      ref={mesh}
      args={[undefined, undefined, Math.max(items.length, 1)]}
      position={[0, 0, 6]}
      frustumCulled={false}
    >
      <planeGeometry args={[1, 1]} />
      <meshBasicMaterial
        map={texture}
        transparent
        blending={THREE.AdditiveBlending}
        depthWrite={false}
        toneMapped={false}
      />
    </instancedMesh>
  );
}

interface CaseProps {
  width: number;
  height: number;
  /** RGB 记录第 6 行的 21 个锚点；未连接时为空数组，用主题的克制色阶。 */
  anchorColors: string[];
  /** 上色上下文：点灯条某一格时回传锚点序号（0–20）。 */
  onPaintAnchor?: (anchorIndex: number) => void;
  /** 外壳、内胆与未连接灯条的配色，随主题变化。 */
  palette: ThemePalette;
}
/**
 * 外壳：沿用 VIA case.tsx 的「侧面截面 + 沿宽度挤出」做法。
 * 截面是一块楔形（后高前低），真机是银色阳极铝 + 前脸导光条。
 */
function Case({ width, height, anchorColors, onPaintAnchor, palette }: CaseProps) {
  const TOP = -5;
  const FRONT_THICK = 19;
  const BACK_THICK = 27;
  const spanY = height + BEZEL_Y * 2;
  const lengthX = width + BEZEL_X * 2;

  const shape = useMemo(() => {
    const profile = new THREE.Shape();
    const half = spanY / 2;
    // 底行（空格一侧）在 -Y，后沿在 +Y；后沿更厚形成楔形。
    profile.moveTo(TOP, half);
    profile.lineTo(TOP, -half);
    profile.lineTo(TOP - FRONT_THICK, -half);
    profile.lineTo(TOP - BACK_THICK, half);
    profile.closePath();
    return profile;
  }, [spanY, TOP, FRONT_THICK, BACK_THICK]);

  // 四段灯条，断点约在整宽的 23%/46%/70%（真机正视图比例）。
  const barGap = lengthX * 0.012;
  const totalBar = lengthX * 0.94;
  const usable = totalBar - barGap * 3;
  const barLayout = useMemo(() => {
    const widths = BAR_SEGMENT_WIDTHS.map((ratio) => usable * ratio);
    return BAR_SEGMENT_BOUNDS.map(([start, end], index) => {
      const segWidth = widths[index] ?? 0;
      const before = widths.slice(0, index).reduce((sum, value) => sum + value, 0);
      return {
        // 组内 z 增大 = 屏幕左移（group 绕 Y 转 -90°，internal z → 世界 -x）。
        // 锚点 0 是物理最左端，所以第 0 段必须落在 z 最大端。
        z: totalBar / 2 - before - index * barGap - segWidth / 2,
        width: segWidth,
        texture: makeLightBarTexture(anchorColors.slice(start, end), palette.barIdle),
      };
    });
  }, [anchorColors, totalBar, usable, barGap, palette]);
  useEffect(
    () => () => {
      for (const segment of barLayout) {
        segment.texture.dispose();
      }
    },
    [barLayout],
  );

  // 实时灯条：10 fps 重画已有 canvas，不重建纹理/几何，也不走 React。
  // 纹理放 ref 里更新，避免 React Compiler 把 useMemo 产物当成不可变对象。
  const barTextures = useRef<THREE.CanvasTexture[]>([]);
  useEffect(() => {
    barTextures.current = barLayout.map((segment) => segment.texture);
  }, [barLayout]);
  const lastBarPaint = useRef(0);
  useFrame(() => {
    const now = performance.now();
    if (now - lastBarPaint.current < 100) {
      return;
    }
    const frame = currentLiveFrame();
    if (!frame) {
      return;
    }
    lastBarPaint.current = now;
    const gain = useWorkspace.getState().previewGain;
    BAR_SEGMENT_BOUNDS.forEach(([start, end], index) => {
      const texture = barTextures.current[index];
      if (!texture) {
        return;
      }
      const canvas = texture.image as HTMLCanvasElement | null;
      if (!canvas) {
        return;
      }
      const colors: string[] = [];
      for (let anchor = start; anchor < end; anchor += 1) {
        colors.push(liveRgbCss(frame, 109 + anchor, true, gain));
      }
      paintLightBar(canvas, colors, palette.barIdle);
      texture.needsUpdate = true;
    });
  });

  const shadow = useMemo(() => makeShadowTexture(), []);
  useEffect(
    () => () => {
      shadow.dispose();
    },
    [shadow],
  );

  return (
    // 组内坐标：x = 竖直（上为正）、y = 前后（空格侧为 -Y）、z = 宽度。
    // 截面画在 XY，沿 Z 挤出；旋转后 x→上、y→前、z→宽。
    <group rotation={[0, -Math.PI / 2, 0]} position={[lengthX / 2, 0, 0]}>
      <mesh castShadow receiveShadow>
        <extrudeGeometry
          args={[
            shape,
            {
              depth: lengthX,
              bevelEnabled: true,
              bevelSize: 2.4,
              bevelThickness: 2.4,
              bevelSegments: 5,
            },
          ]}
        />
        <meshPhongMaterial
          color={palette.caseBase}
          shininess={84}
          specular={palette.caseSpecular}
          flatShading={false}
        />
      </mesh>

      {/* 键区下沉的深色内胆，让键帽像嵌在铝壳里 */}
      <mesh position={[TOP + 0.4, 0, lengthX / 2]} receiveShadow>
        <boxGeometry args={[1.2, spanY - 12, width + 12]} />
        <meshPhongMaterial color={palette.caseInner} shininess={18} specular="#111111" />
      </mesh>

      {/* 前脸导光条：真机四段，每段独立渐变，段间留黑色断口 */}
      {barLayout.map((bar, index) => (
        <group key={index} position={[TOP - 11, -spanY / 2 - 3.4, lengthX / 2 + bar.z]}>
          <mesh>
            <boxGeometry args={[6, 1.4, bar.width]} />
            <meshBasicMaterial map={bar.texture} toneMapped={false} />
          </mesh>
          <mesh position={[0, -1.6, 0]} rotation={[-Math.PI / 2, 0, 0]}>
            <planeGeometry args={[7, bar.width]} />
            <meshBasicMaterial
              map={bar.texture}
              transparent
              opacity={0.26}
              blending={THREE.AdditiveBlending}
              depthWrite={false}
              toneMapped={false}
            />
          </mesh>
        </group>
      ))}

      {/*
        上色命中区：灯条只有 1.4 高，直接点可见网格太细。按 21 个锚点各铺一块
        透明外壳（几何比可见灯条高/厚），点击回传锚点序号；锚点 0 在 z 最大端
        （世界坐标最左），与灯条色块的排布方向一致。
      */}
      {onPaintAnchor
        ? BAR_SEGMENT_BOUNDS.flatMap(([start, end], index) => {
            const bar = barLayout[index];
            if (!bar) {
              return [];
            }
            const count = end - start;
            const slice = bar.width / count;
            return Array.from({ length: count }, (_, offset) => {
              const anchor = start + offset;
              return (
                <mesh
                  key={`anchor-hit-${anchor}`}
                  position={[
                    TOP - 11,
                    -spanY / 2 - 3.4,
                    lengthX / 2 + bar.z + bar.width / 2 - (offset + 0.5) * slice,
                  ]}
                  onClick={(event) => {
                    event.stopPropagation();
                    onPaintAnchor(anchor);
                  }}
                >
                  <boxGeometry args={[10, 4.6, Math.max(slice - 0.2, 0.4)]} />
                  <meshBasicMaterial transparent opacity={0} depthWrite={false} />
                </mesh>
              );
            });
          })
        : null}

      {/* 下方收边的暗槽 */}
      <mesh position={[TOP - 18, -spanY / 2 - 2.6, lengthX / 2]}>
        <boxGeometry args={[2.2, 0.8, lengthX - 26]} />
        <meshPhongMaterial color={palette.caseBase} shininess={40} />
      </mesh>

      {/* 桌面接触阴影（水平面：y × z） */}
      <mesh position={[TOP - BACK_THICK - 1, 0, lengthX / 2]} rotation={[0, Math.PI / 2, 0]}>
        <planeGeometry args={[width + 120, spanY + 110]} />
        <meshBasicMaterial map={shadow} transparent depthWrite={false} />
      </mesh>
    </group>
  );
}

interface BoardProps {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  colorOf: (key: KeyboardKey) => [number, number, number];
  labelOf: (key: KeyboardKey) => string;
  toneOf?: (key: KeyboardKey, label: string) => Tone;
  markOf?: (key: KeyboardKey) => boolean;
  anchorColors: string[];
  /** 点击方向键区右上角方灯。 */
  onArrowLightClick?: () => void;
  arrowLightColor: string;
  reducedMotion: boolean;
  palette: ThemePalette;
}

function Board({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  toneOf,
  markOf,
  anchorColors,
  onArrowLightClick,
  arrowLightColor,
  reducedMotion,
  palette,
}: BoardProps) {
  // 只保留 Draco（本地解码器），Meshopt 关掉：模型没用到 meshopt 扩展。
  const gltf = useGLTF(MODEL_URL, DRACO_PATH, false);
  const rows = useMemo(() => buildRows(layout.keys), [layout.keys]);

  const width = layout.width * UNIT;
  const height = layout.height * UNIT;

  const entries = useMemo(
    () =>
      layout.keys.map((key) => {
        const name = meshNameFor(key, rows.profileOf(key), rows.isLastRow(key));
        const node = gltf.scene.getObjectByName(name) ?? gltf.scene.getObjectByName("K-R4-100");
        const geometry = (node as THREE.Mesh | undefined)?.geometry;
        const desired: [number, number] = [
          Math.max(key.w * UNIT - KEY_GAP, 6),
          Math.max(key.h * UNIT - KEY_GAP, 6),
        ];
        const center: [number, number, number] = [
          (key.x + key.w / 2) * UNIT - width / 2,
          -((key.y + key.h / 2) * UNIT - height / 2),
          0,
        ];
        const label = labelOf(key);
        const tone: Tone = toneOf
          ? toneOf(key, label)
          : (() => {
              const hsl = colorOf(key);
              return {
                background: `#${new THREE.Color().setHSL(...hsl).getHexString()}`,
                foreground: contrastText(hsl),
              };
            })();
        return {
          key,
          geometry,
          desired,
          textureWidth: key.w,
          textureHeight: key.h,
          center,
          tone,
          label: tone.metal ? "" : label,
          marked: markOf?.(key) ?? false,
        };
      }),
    [layout.keys, rows, gltf.scene, colorOf, labelOf, toneOf, markOf, width, height],
  );

  // 方向键区装饰灯（「⊐」导光条 + 方灯）由 D2 接的外部灯控芯片驱动，不在
  // rgb_matrix 里：0x24 推流与逐键上色都改不到它，芯片也没有颜色读回。
  // 3D 颜色只作为本地示意，由「装饰灯」弹层的色板选择，不写设备。

  return (
    <group rotation={[-Math.PI / 2 + 0.16, 0, 0]} position={[0, 0, 0]}>
      <Case width={width} height={height} anchorColors={anchorColors} palette={palette} />
      {/* 键帽底部光晕跟实时帧；上色层的锁定键由键帽本身着色，光晕不遮盖键盘轮廓。 */}
      <KeyGlow keys={layout.keys} width={width} height={height} />
      <ArrowAreaLight
        keys={layout.keys}
        width={width}
        height={height}
        color={arrowLightColor}
      />
      <ArrowSquareLight
        keys={layout.keys}
        width={width}
        height={height}
        color={arrowLightColor}
        {...(onArrowLightClick ? { onClick: onArrowLightClick } : {})}
      />
      <ArrowLightFocusMarker keys={layout.keys} width={width} height={height} />
      {entries.map((entry) =>
        entry.geometry ? (
          <Keycap
            key={entry.key.keyIndex}
            meshName={`nut-key-${entry.key.keyIndex}`}
            geometry={entry.geometry}
            center={entry.center}
            desired={entry.desired}
            textureWidth={entry.textureWidth}
            textureHeight={entry.textureHeight}
            label={entry.label}
            tone={entry.tone}
            marked={entry.marked}
            selected={entry.key.keyIndex === selected}
            selectionColor={palette.selection}
            reducedMotion={reducedMotion}
            onSelect={() => {
              onSelect(entry.key.keyIndex);
            }}
          />
        ) : null,
      )}
    </group>
  );
}

/**
 * 相机：空闲时按视口取全景；选中键后平滑拉近并把这颗键放在画布正中。
 *
 * 改键面板已经并进底部配置坞，画布上不再有右侧浮层，所以注视点就是键帽本身，
 * 不为任何面板让位。键盘由 PresentationControls 旋转，不能只在选中瞬间算一次坐标：
 * 每帧都从场景里的键帽 mesh 取世界坐标，转盘时镜头会跟着键一起走。
 * `autoFocus` 关掉时只复位全景。
 */
function CameraRig({
  width,
  height,
  selected,
  autoFocus,
  focusArrowLight,
  reducedMotion,
  fitViewport,
}: {
  width: number;
  height: number;
  selected: number | null;
  autoFocus: boolean;
  /** 方向键装饰灯浮层打开：聚焦方灯，优先级高于选中键。 */
  focusArrowLight: boolean;
  reducedMotion: boolean;
  /**
   * 取景基准视口（窗口宽 × 常规坞高时的舞台高）。
   *
   * 按它算宽高比与距离，再按「实际画布高 / 基准高」补偿距离：配置坞换档时画布变矮，
   * 但键盘在屏上的像素尺寸不变。不给就按画布自身尺寸取景。
   */
  fitViewport?: { width: number; height: number };
}) {
  const { camera, size, scene } = useThree();
  const currentTarget = useRef(new THREE.Vector3(0, -10, 0));
  const desiredPosition = useRef(new THREE.Vector3());
  const desiredTarget = useRef(new THREE.Vector3());
  const focusPoint = useRef(new THREE.Vector3());
  const viewDirection = useRef(new THREE.Vector3());
  const rightVector = useRef(new THREE.Vector3());
  const initialized = useRef(false);
  // 选中键的 mesh 缓存：`scene.getObjectByName` 是整棵场景树递归，选中期间每帧都查
  // 一次没必要。选中变了、还没解析到、或旧对象已被卸载（parent 为空）时才重查。
  const focusCache = useRef<{ index: number | null; object: THREE.Object3D | null }>({
    index: null,
    object: null,
  });

  const framing = useMemo(() => {
    const perspective = camera as THREE.PerspectiveCamera;
    const vertical = (perspective.fov * Math.PI) / 180;
    const tanHalf = Math.tan(vertical / 2);
    const projectedHeight = height * 0.56;
    const distanceForHeight = projectedHeight / 2 / tanHalf;

    /*
     * 透视投影下「每世界单位占几像素」= 画布高 / (2·d·tan(fov/2))：配置坞换档会让
     * 画布高从 656 掉到 524，即使相机不动，键盘的像素尺寸也会缩一圈，切上下文像在变焦。
     * 这里先按基准视口求距离，再按画布高差补偿，于是坞变高只是上下多露出一点背景。
     */
    const aspect = fitViewport
      ? fitViewport.width / Math.max(fitViewport.height, 1)
      : size.width / Math.max(size.height, 1);
    const distanceForWidth = width / 2 / (tanHalf * aspect);
    const referenceHeight = fitViewport ? fitViewport.height : size.height;
    const compensation = Math.min(
      1.6,
      Math.max(0.6, size.height / Math.max(referenceHeight, 1)),
    );
    /*
     * 舞台特别矮（矮窗口 + 律动面板占了 42vh）时，固定像素尺寸会让键盘顶到坞边：
     * 从 460px 起等比缩一点，宁可小也不裁。宽屏正常尺寸下这一项恒为 1。
     */
    const shortStageGuard = Math.max(1, 460 / Math.max(size.height, 1));
    const distance =
      Math.max(distanceForHeight, distanceForWidth) * 1.08 * compensation * shortStageGuard;
    return {
      position: new THREE.Vector3(0, distance * 1.08, distance * 0.78),
      target: new THREE.Vector3(0, -10, 0),
      distance,
    };
  }, [camera, size.width, size.height, width, height, fitViewport]);

  useEffect(() => {
    if (initialized.current) {
      return;
    }
    initialized.current = true;
    camera.position.copy(framing.position);
    currentTarget.current.copy(framing.target);
    camera.lookAt(currentTarget.current);
  }, [camera, framing]);

  useFrame((_, delta) => {
    let focusObject: THREE.Object3D | undefined;
    const focusKey = focusArrowLight ? -1 : selected;
    if (focusArrowLight || (selected !== null && autoFocus)) {
      const cached = focusCache.current;
      if (cached.index !== focusKey || cached.object === null || cached.object.parent === null) {
        cached.index = focusKey;
        cached.object =
          scene.getObjectByName(
            focusArrowLight ? ARROW_LIGHT_FOCUS_NAME : `nut-key-${selected}`,
          ) ?? null;
      }
      focusObject = cached.object ?? undefined;
    }
    if (focusObject) {
      focusObject.updateWorldMatrix(true, false);
      focusObject.getWorldPosition(focusPoint.current);
      const direction = viewDirection.current
        .copy(framing.position)
        .sub(framing.target)
        .normalize();
      // 键帽大约一屏放 4–5 颗；装饰灯要连 C 形灯条一起看全，所以拉得比键帽稍远。
      const focusDistance = focusArrowLight
        ? Math.min(155, framing.distance * 0.34)
        : Math.min(180, framing.distance * 0.38);

      /*
       * 右侧是键位检查器 / 装饰灯浮层，特写不能落在面板底下：
       * 把注视点沿相机右方向平移，物体就会出现在画面左侧的空白区。
       */
      const perspective = camera as THREE.PerspectiveCamera;
      const tanHalf = Math.tan((perspective.fov * Math.PI) / 360);
      const aspect = size.width / Math.max(size.height, 1);
      const halfWidthAtFocus = focusDistance * tanHalf * aspect;
      const shift = (FOCUS_SIDE_PANEL_PX / Math.max(size.width, 1)) * halfWidthAtFocus;
      const right = rightVector.current.crossVectors(camera.up, direction).normalize();

      desiredTarget.current.copy(focusPoint.current).addScaledVector(right, shift);
      desiredPosition.current
        .copy(desiredTarget.current)
        .addScaledVector(direction, focusDistance);
    } else {
      desiredPosition.current.copy(framing.position);
      desiredTarget.current.copy(framing.target);
    }

    const t = reducedMotion ? 1 : 1 - Math.exp(-delta * 7);
    camera.position.lerp(desiredPosition.current, t);
    currentTarget.current.lerp(desiredTarget.current, t);
    camera.lookAt(currentTarget.current);
  });

  return null;
}

const KEY_MESH_NAME = /^nut-key-(\d+)$/;

/**
 * 3D 键帽的拖放上色入口。
 *
 * HTML5 拖拽事件只到 DOM（canvas）层，R3F 的 mesh 收不到 drop；这里在 canvas 上
 * 监听原生 dragover/drop，再用相机做一次射线拾取，命中键帽网格就按网格名取键位号。
 */
function PaintDropCatcher({
  onDropPaint,
}: {
  onDropPaint: (keyIndex: number, color: HsColor | null) => void;
}) {
  const { gl, camera, scene } = useThree();

  useEffect(() => {
    const element = gl.domElement;
    const onDragOver = (event: DragEvent): void => {
      if (hasPaintDrag(event.dataTransfer)) {
        event.preventDefault();
        if (event.dataTransfer) {
          event.dataTransfer.dropEffect = "copy";
        }
      }
    };
    const onDrop = (event: DragEvent): void => {
      const raw = readPaintDrag(event.dataTransfer);
      if (!raw) {
        return;
      }
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      const ndc = new THREE.Vector2(
        ((event.clientX - rect.left) / rect.width) * 2 - 1,
        -((event.clientY - rect.top) / rect.height) * 2 + 1,
      );
      const raycaster = new THREE.Raycaster();
      raycaster.setFromCamera(ndc, camera);
      const hits = raycaster.intersectObjects(scene.children, true);
      for (const hit of hits) {
        let object: THREE.Object3D | null = hit.object;
        while (object) {
          const match = KEY_MESH_NAME.exec(object.name);
          if (match) {
            const color = parsePaintDrag(raw);
            if (color === null && !isEraseDrag(raw)) {
              return;
            }
            onDropPaint(Number(match[1]), color);
            return;
          }
          object = object.parent;
        }
      }
    };
    element.addEventListener("dragover", onDragOver);
    element.addEventListener("drop", onDrop);
    return () => {
      element.removeEventListener("dragover", onDragOver);
      element.removeEventListener("drop", onDrop);
    };
  }, [gl, camera, scene, onDropPaint]);

  return null;
}

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  colorOf: (key: KeyboardKey) => [number, number, number];
  labelOf: (key: KeyboardKey) => string;
  toneOf?: (key: KeyboardKey, label: string) => Tone;
  markOf?: (key: KeyboardKey) => boolean;
  /** RGB 锚点颜色（前灯条），空数组用默认彩虹。 */
  anchorColors?: string[];
  /** 底栏色块拖到键帽：null 表示删除色。 */
  onDropPaint?: (keyIndex: number, color: HsColor | null) => void;
  /** 点击方向键区右上角方灯。 */
  onArrowLightClick?: () => void;
  /** 装饰灯预览色；硬件无读回，仅本地示意。 */
  arrowLightColor?: string;
  /** 方向键装饰灯浮层打开时，相机聚焦到方形装饰灯。 */
  focusArrowLight?: boolean;
  reducedMotion?: boolean;
  /** 选中键后镜头平滑聚焦；关掉只保留选中高亮。 */
  autoFocus?: boolean;
  /** 取景基准视口（窗口宽 × 常规坞高时的舞台高），保证坞高变化时键盘不缩放。 */
  fitViewport?: { width: number; height: number };
  /**
   * WebGL 上下文丢失/创建失败时通知外层退回 2D。
   * 回调里不要尝试恢复上下文：外层会卸载本组件再重挂载，比原地恢复更可靠。
   */
  onContextLost?: (reason: string) => void;
}

export function ViaKeyboard({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  toneOf,
  markOf,
  anchorColors = [],
  onDropPaint,
  onArrowLightClick,
  arrowLightColor = ARROW_LIGHT_FALLBACK,
  focusArrowLight = false,
  reducedMotion = false,
  autoFocus = true,
  fitViewport,
  onContextLost,
}: Props) {
  const width = layout.width * UNIT + BEZEL_X * 2;
  const height = layout.height * UNIT + BEZEL_Y * 2;

  // 3D 读不到 CSS 变量，外壳/灯光/未连接灯条都从 theme.ts 取同一套值。
  // 只改材质与灯光属性，不重建几何；纹理随 palette 变化由 Case 内的
  // useMemo 重新生成，旧纹理在既有 cleanup 里 dispose()。
  const themeId = useWorkspace((state) => state.themeId);
  const palette = useMemo(() => themeOf(themeId).palette, [themeId]);

  const handleContextLost = useCallback(
    (event: Event) => {
      const canvas = event.target;
      // three 的 WebGLRenderer.dispose() 里会调 forceContextLoss()，卸载/切 2D 时
      // 同样会触发这个事件。等一拍再看 canvas 还在不在文档里：已经移除就是正常卸载，
      // 不能当成「上下文丢失」把人踢回 2D（2026-11-30 GLB 加载失败时就误报过一次）。
      window.setTimeout(() => {
        if (!(canvas instanceof HTMLCanvasElement) || !canvas.isConnected) {
          return;
        }
        onContextLost?.("WebGL 上下文丢失");
      }, 400);
    },
    [onContextLost],
  );

  return (
    <Canvas
      shadows
      dpr={[1, 1.75]}
      camera={{ position: [0, 260, 380], fov: 30, near: 1, far: 8000 }}
      gl={{ antialias: true, alpha: true }}
      style={{ width: "100%", height: "100%" }}
      onCreated={({ gl }) => {
        // 上下文丢失后这个 canvas 会被外层整块卸载替换，监听随元素一起销毁，
        // 不需要单独解绑；挂载期间只注册一次，避免重复回调。
        gl.domElement.addEventListener("webglcontextlost", handleContextLost);
      }}
    >
      {/* 环境光压到 0.34、主光提到 1.45：键帽顶/侧、外壳与内胆之间才有明暗层次，
          否则平光下整块键盘会糊成一片灰。 */}
      <ambientLight intensity={0.34} />
      <directionalLight
        position={[0, 340, 220]}
        intensity={1.45}
        castShadow
        shadow-mapSize-width={2048}
        shadow-mapSize-height={2048}
        shadow-camera-left={-width / 2 - 40}
        shadow-camera-right={width / 2 + 40}
        shadow-camera-top={height}
        shadow-camera-bottom={-height}
      />
      <directionalLight position={[-220, 180, 160]} intensity={0.35} color={palette.lightCool} />
      <pointLight position={[-240, 90, 140]} intensity={0.4} color={palette.lightCool} />
      <pointLight position={[240, 80, 140]} intensity={0.3} color={palette.lightWarm} />
      <CameraRig
        width={width}
        height={height}
        selected={selected}
        autoFocus={autoFocus}
        focusArrowLight={focusArrowLight}
        reducedMotion={reducedMotion}
        {...(fitViewport !== undefined ? { fitViewport } : {})}
      />
      {onDropPaint ? <PaintDropCatcher onDropPaint={onDropPaint} /> : null}
      <PresentationControls
        global
        snap={!reducedMotion}
        speed={1.2}
        zoom={0.9}
        polar={[-Math.PI / 12, Math.PI / 12]}
        azimuth={[-Math.PI / 18, Math.PI / 18]}
        damping={reducedMotion ? 0 : 0.18}
      >
        <Board
          layout={layout}
          selected={selected}
          onSelect={onSelect}
          colorOf={colorOf}
          labelOf={labelOf}
          {...(toneOf ? { toneOf } : {})}
          {...(markOf ? { markOf } : {})}
          anchorColors={anchorColors}
          {...(onArrowLightClick ? { onArrowLightClick } : {})}
          arrowLightColor={arrowLightColor}
          reducedMotion={reducedMotion}
          palette={palette}
        />
      </PresentationControls>
    </Canvas>
  );
}

useGLTF.preload(MODEL_URL, DRACO_PATH, false);
