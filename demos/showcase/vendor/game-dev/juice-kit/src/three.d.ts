import type { FlashTarget, Juice, ScaleLike } from "./index.js";

export interface CameraLike { rotation: { x: number; y: number; z: number } }
export interface RendererLike { render(scene: unknown, camera: unknown): void }
export interface ColorLike { r: number; g: number; b: number }
export interface MaterialLike { emissive?: ColorLike; color?: ColorLike }

export function createCameraShake(juice: Juice, camera: CameraLike): {
  /** Add the shake rotation. Call after the camera controller, before rendering. */
  apply(): void;
  /** Remove it again. Call after rendering. */
  restore(): void;
  render(renderer: RendererLike, scene: unknown): void;
};

export function flashTarget(material: MaterialLike, opts?: {
  color?: ColorLike;
  /** The mesh or group, so juice.fire() can also squash it. */
  object?: { scale: ScaleLike };
  /** Drive your outline width (0..1) under reduce motion. */
  outline?: (value: number) => void;
  outlineStrength?: number;
}): FlashTarget & { material: MaterialLike };

export function createSimStepper(stepMs: number, step: (stepMs: number) => void): (simDtMs: number) => number;
