import { OrbitControls } from "@react-three/drei";
import { Canvas, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";

import { hsToHsl, keyHs, type Nut108Layout } from "./layout";

interface Props {
  layout: Nut108Layout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
}

interface PlacedKey {
  keyIndex: number;
  hsl: [number, number, number];
  position: [number, number, number];
  scale: [number, number, number];
}

/**
 * 109 颗键用一个 InstancedMesh 绘制：一次 draw call。
 * 颜色走 `instanceColor`，选中的键置白；`frameloop="demand"` 下由 effect 触发重绘。
 */
function Keycaps({ layout, selected, onSelect }: Props) {
  const mesh = useRef<THREE.InstancedMesh>(null);
  const { invalidate } = useThree();
  const scratch = useMemo(() => new THREE.Object3D(), []);
  const color = useMemo(() => new THREE.Color(), []);
  const patchedMaterial = useRef(false);

  const placed = useMemo<PlacedKey[]>(
    () =>
      layout.keys.map((key) => ({
        keyIndex: key.keyIndex,
        hsl: hsToHsl(keyHs(key, layout)),
        // 布局坐标（0..22, 0..6.5）平移到以中心为原点
        position: [
          key.x + key.w / 2 - layout.width / 2,
          key.h / 2,
          key.y + key.h / 2 - layout.height / 2,
        ],
        scale: [key.w * 0.92, Math.max(key.h, 0.6), key.h * 0.92],
      })),
    [layout],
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

/** 3D 键盘 spike：合并几何 + 按需渲染。M4 再把 VIA 的键帽/外壳移植进来。 */
export function Keyboard3D({ layout, selected, onSelect }: Props) {
  return (
    <Canvas
      frameloop="demand"
      dpr={[1, 1.5]}
      shadows
      camera={{ position: [0, 16, 14], fov: 42 }}
      gl={{ antialias: true }}
      style={{ width: "100%", height: "100%" }}
    >
      <color attach="background" args={["#111318"]} />
      <ambientLight intensity={0.45} />
      <directionalLight position={[8, 18, 10]} intensity={0.9} castShadow />
      <Keycaps layout={layout} selected={selected} onSelect={onSelect} />
      <OrbitControls enablePan={false} minDistance={10} maxDistance={40} />
    </Canvas>
  );
}
