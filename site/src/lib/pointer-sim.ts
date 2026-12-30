import { applyKey, createInitialState, getCurrentStep } from "$lib/core";
import type { AppConfig, Point, Region } from "$lib/core";

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function easeInOutCubic(t: number): number {
  const u = clamp(t, 0, 1);
  return u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
}

export function easeOutCubic(t: number): number {
  const u = clamp(t, 0, 1);
  return 1 - Math.pow(1 - u, 3);
}

/**
 * Evaluates a gentle curved pointer path modeled after Clickey's smoothMove
 * quadratic/cubic Bezier arc so simulated cursor motion feels organic.
 */
export function sampleCurvedPath(
  from: Point,
  to: Point,
  progress: number,
  options?: { curveAlong?: number; curveSpread?: number; bendSign?: number },
): Point {
  const t = easeInOutCubic(progress);
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const dist = Math.hypot(dx, dy);

  if (dist < 1) {
    return { x: to.x, y: to.y };
  }

  const curveAlong = options?.curveAlong ?? 0.45;
  const curveSpread = options?.curveSpread ?? 0.1;
  const bendSign = options?.bendSign ?? (dx >= 0 ? -1 : 1);

  const nx = -dy / dist;
  const ny = dx / dist;
  const ctrlX = from.x + dx * curveAlong + nx * dist * curveSpread * bendSign;
  const ctrlY = from.y + dy * curveAlong + ny * dist * curveSpread * bendSign;

  const oneMinusT = 1 - t;
  return {
    x:
      oneMinusT * oneMinusT * from.x + 2 * oneMinusT * t * ctrlX + t * t * to.x,
    y:
      oneMinusT * oneMinusT * from.y + 2 * oneMinusT * t * ctrlY + t * t * to.y,
  };
}

export function interpolateRegion(
  from: Region,
  to: Region,
  progress: number,
): Region {
  const t = easeOutCubic(progress);
  return {
    x: from.x + (to.x - from.x) * t,
    y: from.y + (to.y - from.y) * t,
    width: from.width + (to.width - from.width) * t,
    height: from.height + (to.height - from.height) * t,
  };
}

/**
 * Computes the genuine Clickey Core Engine key sequence required to narrow
 * from `baseRegion` to the cell containing `target`.
 */
export function resolveKeysForPoint(
  config: AppConfig,
  baseRegion: Region,
  target: Point,
  maxSteps?: number,
): { keys: string[]; landingPoint: Point; finalRegion: Region } {
  let state = createInitialState(config, baseRegion);
  const keys: string[] = [];
  let landingPoint: Point = {
    x: Math.round(baseRegion.x + baseRegion.width / 2),
    y: Math.round(baseRegion.y + baseRegion.height / 2),
  };

  while (!state.done) {
    if (maxSteps !== undefined && keys.length >= maxSteps) {
      break;
    }

    const step = getCurrentStep(config, state);
    if (!step || step.keys.length === 0) {
      break;
    }

    const relX = clamp(
      (target.x - state.region.x) / Math.max(1, state.region.width),
      0,
      0.999999,
    );
    const relY = clamp(
      (target.y - state.region.y) / Math.max(1, state.region.height),
      0,
      0.999999,
    );

    const col = Math.min(step.cols - 1, Math.floor(relX * step.cols));
    const row = Math.min(step.rows - 1, Math.floor(relY * step.rows));
    const index = row * step.cols + col;
    const key = step.keys[index];
    if (!key) {
      break;
    }

    keys.push(key);
    const result = applyKey(config, state, key);
    state = result.state;
    if (result.clickPoint) {
      landingPoint = result.clickPoint;
    } else {
      landingPoint = {
        x: Math.round(state.region.x + state.region.width / 2),
        y: Math.round(state.region.y + state.region.height / 2),
      };
    }
  }

  return { keys, landingPoint, finalRegion: state.region };
}
