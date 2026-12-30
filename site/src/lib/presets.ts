import type { AppConfig, Layer } from "$lib/core";
import rawDefaultConfig from "$lib/shared/default-config.json";

export type LayerPresetId = "default" | "grid3x3" | "compact";
export type PaletteId = "classic" | "midnight" | "amber";

export interface PaletteOption {
  id: PaletteId;
  maskColor: string;
  lineColor: string;
  textColor: string;
  swatch: string;
}

export const PALETTES: PaletteOption[] = [
  {
    id: "classic",
    maskColor: "#000000",
    lineColor: "#ffffff",
    textColor: "#ffffff",
    swatch: "#18181b",
  },
  {
    id: "midnight",
    maskColor: "#061121",
    lineColor: "#38bdf8",
    textColor: "#e0f2fe",
    swatch: "#0c4a6e",
  },
  {
    id: "amber",
    maskColor: "#140e05",
    lineColor: "#fbbf24",
    textColor: "#fef3c7",
    swatch: "#78350f",
  },
];

const DEFAULT_CONFIG = JSON.parse(
  JSON.stringify(rawDefaultConfig),
) as AppConfig;

const GRID_3X3_KEYS = ["q", "w", "e", "a", "s", "d", "z", "x", "c"];
const GRID_3X5_KEYS = [
  "q",
  "w",
  "e",
  "r",
  "t",
  "a",
  "s",
  "d",
  "f",
  "g",
  "z",
  "x",
  "c",
  "v",
  "b",
];

export function cloneConfig(config: AppConfig): AppConfig {
  return JSON.parse(JSON.stringify(config)) as AppConfig;
}

export function createBaseSiteConfig(): AppConfig {
  const cfg = cloneConfig(DEFAULT_CONFIG);
  // Keep default desktop 5-action cycle enabled in the web sandbox
  cfg.mouse.actionCycle = ["left", "right", "middle", "moveOnly", "drag"];
  cfg.mouse.disabledActions = [];
  return cfg;
}

export function layersForPreset(preset: LayerPresetId): {
  layers: Layer[];
  layerSizePx: number[];
} {
  if (preset === "grid3x3") {
    return {
      layers: [
        { mode: "single", rows: 3, cols: 3, keys: [...GRID_3X3_KEYS] },
        { mode: "single", rows: 3, cols: 3, keys: [...GRID_3X3_KEYS] },
        { mode: "single", rows: 3, cols: 3, keys: [...GRID_3X3_KEYS] },
      ],
      layerSizePx: [24, 16, 11],
    };
  }

  if (preset === "compact") {
    return {
      layers: [
        { mode: "single", rows: 3, cols: 5, keys: [...GRID_3X5_KEYS] },
        { mode: "single", rows: 3, cols: 3, keys: [...GRID_3X3_KEYS] },
      ],
      layerSizePx: [22, 14],
    };
  }

  const base = createBaseSiteConfig();
  return {
    layers: base.layers,
    layerSizePx: [...base.overlay.font.layerSizePx],
  };
}

export function applyPresetToConfig(
  current: AppConfig,
  preset: LayerPresetId,
): AppConfig {
  const next = cloneConfig(current);
  const { layers, layerSizePx } = layersForPreset(preset);
  next.layers = layers;
  next.overlay.font.layerSizePx = layerSizePx;
  return next;
}

export function applyPaletteToConfig(
  current: AppConfig,
  paletteId: PaletteId,
): AppConfig {
  const palette = PALETTES.find((item) => item.id === paletteId) ?? PALETTES[0];
  const next = cloneConfig(current);
  next.overlay.maskColor = palette.maskColor;
  next.overlay.lineColor = palette.lineColor;
  next.overlay.textColor = palette.textColor;
  return next;
}
