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
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";

import type { KeyboardKey, KeyboardLayout } from "../../store/app";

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

function contrastText(hsl: [number, number, number]): string {
  const color = new THREE.Color().setHSL(hsl[0], hsl[1], hsl[2]);
  const luminance = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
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
  reducedMotion: boolean;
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
  reducedMotion,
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
    const target = selected ? 1.6 : hovered ? 0.9 : 0;
    if (mesh.current) {
      // reduced-motion 下直接就位，不做逐帧插值动效
      mesh.current.position.z = reducedMotion
        ? target
        : mesh.current.position.z + (target - mesh.current.position.z) * 0.25;
    }
  });

  const emissive = selected ? "#c0c0c0" : marked ? "#a0a0a0" : "#808080";
  const emissiveIntensity = selected ? 0.5 : marked ? 0.35 : 0.3;

  return (
    <mesh
      ref={mesh}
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
          shininess={45}
          specular="#2a2a2a"
          emissive={emissive}
          emissiveIntensity={emissiveIntensity}
        />
      )}
    </mesh>
  );
}

/**
 * 前脸导光条的一段。真机是 4 段，每段内部是连续渐变，段与段之间有黑色断口。
 * `colors` 来自 RGB 记录第 6 行的锚点（一段 5–6 颗），没有数据时退回彩虹。
 */
function makeLightBarTexture(colors: string[]): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 8;
  const context = canvas.getContext("2d");
  if (context) {
    const gradient = context.createLinearGradient(0, 0, canvas.width, 0);
    const stops = colors.length
      ? colors
      : ["#ff3b30", "#ff9f0a", "#ffe83b", "#3ddc84", "#32d4e0", "#4a7dff", "#c04bff"];
    stops.forEach((color, index) => {
      gradient.addColorStop(stops.length === 1 ? 0 : index / (stops.length - 1), color);
    });
    context.fillStyle = gradient;
    context.fillRect(0, 0, canvas.width, canvas.height);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.wrapS = THREE.ClampToEdgeWrapping;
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

interface CaseProps {
  width: number;
  height: number;
  /** RGB 记录第 6 行的 21 个锚点；空数组时用默认彩虹。 */
  anchorColors: string[];
}

/**
 * 外壳：沿用 VIA case.tsx 的「侧面截面 + 沿宽度挤出」做法。
 * 截面是一块楔形（后高前低），真机是银色阳极铝 + 前脸导光条。
 */
function Case({ width, height, anchorColors }: CaseProps) {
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
        z: -totalBar / 2 + before + index * barGap + segWidth / 2,
        width: segWidth,
        texture: makeLightBarTexture(anchorColors.slice(start, end)),
      };
    });
  }, [anchorColors, totalBar, usable, barGap]);
  useEffect(
    () => () => {
      for (const segment of barLayout) {
        segment.texture.dispose();
      }
    },
    [barLayout],
  );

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
          color="#8f8c87"
          shininess={70}
          specular="#e8e4dc"
          flatShading={false}
        />
      </mesh>

      {/* 键区下沉的深色内胆，让键帽像嵌在铝壳里 */}
      <mesh position={[TOP + 0.4, 0, lengthX / 2]} receiveShadow>
        <boxGeometry args={[1.2, spanY - 12, width + 12]} />
        <meshPhongMaterial color="#211f1d" shininess={18} specular="#111111" />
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

      {/* 下方收边的暗槽 */}
      <mesh position={[TOP - 18, -spanY / 2 - 2.6, lengthX / 2]}>
        <boxGeometry args={[2.2, 0.8, lengthX - 26]} />
        <meshPhongMaterial color="#8f8c86" shininess={40} />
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
  reducedMotion: boolean;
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
  reducedMotion,
}: BoardProps) {
  // 只保留 Draco（本地解码器），Meshopt 关掉：模型没用到 meshopt 扩展。
  const gltf = useGLTF(MODEL_URL, DRACO_PATH, false);
  const rows = useMemo(() => buildRows(layout.keys), [layout.keys]);

  const width = layout.width * UNIT;
  const height = layout.height * UNIT;

  const fRowOffset = 0;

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
          -((key.y + key.h / 2 + (0)) * UNIT - height / 2),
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

  return (
    <group rotation={[-Math.PI / 2 + 0.16, 0, 0]} position={[0, 0, 0]}>
      <Case width={width} height={height} anchorColors={anchorColors} />
      {entries.map((entry) =>
        entry.geometry ? (
          <Keycap
            key={entry.key.keyIndex}
            geometry={entry.geometry}
            center={entry.center}
            desired={entry.desired}
            textureWidth={entry.textureWidth}
            textureHeight={entry.textureHeight}
            label={entry.label}
            tone={entry.tone}
            marked={entry.marked}
            selected={entry.key.keyIndex === selected}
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

function FitCamera({ width, height }: { width: number; height: number }) {
  const { camera, size } = useThree();
  useEffect(() => {
    const perspective = camera as THREE.PerspectiveCamera;
    const aspect = size.width / Math.max(size.height, 1);
    const vertical = (perspective.fov * Math.PI) / 180;
    const projectedHeight = height * 0.56;
    const distanceForHeight = projectedHeight / 2 / Math.tan(vertical / 2);
    const distanceForWidth = width / 2 / (Math.tan(vertical / 2) * aspect);
    const distance = Math.max(distanceForHeight, distanceForWidth) * 1.22;
    perspective.position.set(0, distance * 1.08, distance * 0.78);
    perspective.lookAt(0, -10, 0);
    perspective.updateProjectionMatrix();
  }, [camera, size, width, height]);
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
  reducedMotion?: boolean;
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
  reducedMotion = false,
  onContextLost,
}: Props) {
  const width = layout.width * UNIT + BEZEL_X * 2;
  const height = layout.height * UNIT + BEZEL_Y * 2;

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
      <ambientLight intensity={0.5} />
      <directionalLight
        position={[0, 340, 220]}
        intensity={1.25}
        castShadow
        shadow-mapSize-width={2048}
        shadow-mapSize-height={2048}
        shadow-camera-left={-width / 2 - 40}
        shadow-camera-right={width / 2 + 40}
        shadow-camera-top={height}
        shadow-camera-bottom={-height}
      />
      <directionalLight position={[-220, 180, 160]} intensity={0.35} color="#dfe8ff" />
      <pointLight position={[-240, 90, 140]} intensity={0.4} color="#bfe6ff" />
      <pointLight position={[240, 80, 140]} intensity={0.3} color="#ffd2b0" />
      <FitCamera width={width} height={height} />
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
          reducedMotion={reducedMotion}
        />
      </PresentationControls>
    </Canvas>
  );
}

useGLTF.preload(MODEL_URL, DRACO_PATH, false);
