// Types for the Phaser 4 glue. It takes a Phaser.Game and imports no engine.
import type { GameHarness, SceneReport } from "./install.mjs";

type PhaserGame = any; // Phaser.Game; typed loosely so the kit does not depend on phaser's typings

export function phaserSceneReport(phaserGame: PhaserGame, options?: { scenes?: unknown[] }):
  Pick<SceneReport, "viewport" | "entities"> & { canvas_rect: [number, number, number, number] };

export function renderOnDemand(phaserGame: PhaserGame, options?: { busy?: () => boolean; enabled?: boolean }): {
  idle(): boolean;
  wake(reason?: string): void;
  readonly stats: { wakes: number; sleeps: number; running: boolean };
};

export function bootPhaser(phaserGame: PhaserGame, harness: Pick<GameHarness, "clock">, options?: { maxSteps?: number }): Promise<void>;
