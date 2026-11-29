import { OrbitControls } from "@react-three/drei";
import { Canvas, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";

import type { KeyboardKey, KeyboardLayout } from "../store/app";

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  /** 返回 `[h, s, l]`（0–1）。 */
  colorOf: (key: KeyboardKey) => [number, number, number];
  /** 关闭 spring/动画（reduced-motion）。 */
  reducedMotion?: boolean;
}

interface PlacedKey {
  keyIndex: number;
  hsl: [number, number, number];
  position: [number, number, number];
  scale: [number, number, number];
}

/**
 * 109 颗键用一个 InstancedMesh 绘制：一次 draw call。
 * 颜色走 `instanceColor`，选中键混白；`frameloop="demand"` 下由 effect 触发重绘。
 */
function Keycaps({ layout, selected, onSelect, colorOf }: Omit<Props, "reducedMotion">) {
  const mesh = useRef<THREE.InstancedMesh>(null);
  const { invalidate } = useThree();
  const scratch = useMemo(() => new THREE.Object3D(), []);
  const color = useMemo(() => new THREE.Color(), []);
  const patchedMaterial = useRef(false);

  const placed = useMemo<PlacedKey[]>(
    () =>
      layout.keys.map((key) => ({
        keyIndex: key.keyIndex,
        hsl: colorOf(key),
        position: [
          key.x + key.w / 2 - layout.width / 2,
          key.h / 2,
          key.y + key.h / 2 - layout.height / 2,
        ],
        scale: [key.w * 0.92, Math.max(key.h, 0.6), key.h * 0.92],
      })),
    [layout, colorOf],
  );

  useEffect(() => {
    const target = mesh.current;
    if (!target) {
      return;
    }
    placed.forEach(({ keyIndex, hsl, position, scale }, index) => {
      scratch.position.set(...position);
      scratch.scale.set(...scale);
      scratch.updateMatrix();
      target.setMatrixAt(index, scratch.matrix);
      color.setHSL(...hsl);
      if (keyIndex === selected) {
        color.lerp(new THREE.Color("#ffffff"), 0.75);
      }
      target.setColorAt(index, color);
    });
    target.instanceMatrix.needsUpdate = true;
    if (target.instanceColor) {
      target.instanceColor.needsUpdate = true;
    }
    // 首次创建 instanceColor 后必须重编材质，否则着色器没有 USE_INSTANCING_COLOR
    if (!patchedMaterial.current) {
      const material = Array.isArray(target.material) ? target.material[0] : target.material;
      if (material) {
        material.needsUpdate = true;
      }
      patchedMaterial.current = true;
    }
    invalidate();
  }, [placed, selected, scratch, color, invalidate, patchedMaterial]);

  return (
    <instancedMesh
      ref={mesh}
      args={[undefined, undefined, placed.length]}
      castShadow
      receiveShadow
      onClick={(event) => {
        event.stopPropagation();
        if (event.instanceId !== undefined) {
          onSelect(event.instanceId);
        }
      }}
    >
      <boxGeometry args={[1, 0.9, 1]} />
      <meshStandardMaterial roughness={0.45} metalness={0.05} />
    </instancedMesh>
  );
}

/** 按画布宽高比把相机拉到刚好容下整块键盘的位置。 */
function FitCamera({ width }: { width: number }) {
  const { camera, size } = useThree();

  useEffect(() => {
    const perspective = camera as THREE.PerspectiveCamera;
    const verticalFov = (perspective.fov * Math.PI) / 180;
    const aspect = size.width / Math.max(size.height, 1);
    const horizontalFov = 2 * Math.atan(Math.tan(verticalFov / 2) * aspect);
    const byWidth = width / 2 / Math.tan(horizontalFov / 2);
    const byDepth = 3.6 / Math.tan(verticalFov / 2);
    const distance = Math.max(10, byWidth * 1.1, byDepth * 1.1);
    camera.position.set(0, distance * 0.66, distance * 0.75);
    camera.lookAt(0, 0.2, 0);
    camera.updateProjectionMatrix();
  }, [camera, size, width]);

  return null;
}

/** 3D 键盘：合并几何 + 按需渲染。 */
export function Keyboard3D({ layout, selected, onSelect, colorOf }: Props) {
  return (
    <Canvas
      frameloop="demand"
      dpr={[1, 1.5]}
      shadows
      camera={{ position: [0, 12.5, 11.5], fov: 45 }}
      gl={{ antialias: true }}
      style={{ width: "100%", height: "100%" }}
    >
      <color attach="background" args={["#111318"]} />
      <ambientLight intensity={0.45} />
      <directionalLight position={[8, 18, 10]} intensity={0.9} castShadow />
      <FitCamera width={layout.width} />
      <Keycaps layout={layout} selected={selected} onSelect={onSelect} colorOf={colorOf} />
      <OrbitControls enablePan={false} target={[0, 0.2, 0]} minDistance={8} maxDistance={34} />
    </Canvas>
  );
}
