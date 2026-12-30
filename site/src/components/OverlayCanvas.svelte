<script lang="ts">
  import { getCurrentStep } from "$lib/core";
  import type {
    AppConfig,
    CurrentStep,
    MouseAction,
    Point,
    Region,
    RuntimeState,
  } from "$lib/core";

  let {
    config,
    runtime,
    baseRegion,
    displayRegion = null,
    activeAction = "left",
    dragStartPoint = null,
    actionHintText = "",
    actionHintOpacity = 0,
    overlayOpacity = 1,
    showCenterReticle = true,
    fontScale = 1,
  } = $props<{
    config: AppConfig;
    runtime: RuntimeState | null;
    baseRegion: Region;
    displayRegion?: Region | null;
    activeAction?: MouseAction;
    dragStartPoint?: Point | null;
    actionHintText?: string;
    actionHintOpacity?: number;
    overlayOpacity?: number;
    showCenterReticle?: boolean;
    fontScale?: number;
  }>();

  let canvas: HTMLCanvasElement | null = null;
  let canvasWidth = $state(0);
  let canvasHeight = $state(0);

  function isLightHex(color: string): boolean {
    if (!color.startsWith("#") || color.length !== 7) {
      return false;
    }
    const r = Number.parseInt(color.slice(1, 3), 16);
    const g = Number.parseInt(color.slice(3, 5), 16);
    const b = Number.parseInt(color.slice(5, 7), 16);
    return (r * 299 + g * 587 + b * 114) / 1000 > 155;
  }

  function withAlpha(color: string, alpha: number, fallback: string): string {
    if (!color.startsWith("#")) {
      return fallback;
    }
    const hex = color.slice(1);
    if (hex.length !== 6) {
      return fallback;
    }
    const clamped = Math.round(Math.min(Math.max(alpha, 0), 1) * 255)
      .toString(16)
      .padStart(2, "0");
    return `${color}${clamped}`;
  }

  function formatKeyLabel(key: string): string {
    if (key === " ") {
      return "SPACE";
    }
    return key.length === 1 ? key.toUpperCase() : key.toUpperCase();
  }

  function getDisplayGrid(
    cfg: AppConfig,
    state: RuntimeState,
    step: CurrentStep,
  ) {
    if (step.mode !== "combo" || step.stage !== 0) {
      return {
        rows: step.rows,
        cols: step.cols,
        keys: step.keys.map(formatKeyLabel),
      };
    }

    const layer = cfg.layers[state.layerIndex];
    if (!layer || layer.mode !== "combo") {
      return {
        rows: step.rows,
        cols: step.cols,
        keys: step.keys.map(formatKeyLabel),
      };
    }

    const rowKeys = layer.stage1.keys;
    const colKeys = layer.stage0.keys;
    if (!rowKeys.length || !colKeys.length) {
      return {
        rows: step.rows,
        cols: step.cols,
        keys: step.keys.map(formatKeyLabel),
      };
    }

    const labels: string[] = [];
    for (const rowKey of rowKeys) {
      for (const colKey of colKeys) {
        labels.push(`${formatKeyLabel(colKey)}${formatKeyLabel(rowKey)}`);
      }
    }

    return { rows: rowKeys.length, cols: colKeys.length, keys: labels };
  }

  function resolveLayerFontSize(cfg: AppConfig, state: RuntimeState): number {
    const fallback = Math.max(8, Math.round(cfg.overlay.font.sizePx));
    const perLayer = cfg.overlay.font.layerSizePx;
    if (!Array.isArray(perLayer)) {
      return fallback;
    }
    const candidate = perLayer[state.layerIndex];
    if (!Number.isFinite(candidate) || candidate <= 0) {
      return fallback;
    }
    return Math.round(candidate);
  }

  function draw() {
    if (!canvas) {
      return;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return;
    }

    const rect = canvas.getBoundingClientRect();
    const cssWidth = rect.width || canvasWidth;
    const cssHeight = rect.height || canvasHeight;
    if (cssWidth <= 0 || cssHeight <= 0) {
      return;
    }

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const targetW = Math.max(1, Math.round(cssWidth * dpr));
    const targetH = Math.max(1, Math.round(cssHeight * dpr));
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cssWidth, cssHeight);

    if (!runtime || overlayOpacity <= 0.001) {
      return;
    }

    const step = getCurrentStep(config, runtime);
    if (!step) {
      return;
    }

    const activeRegion = displayRegion ?? runtime.region;
    const scaleX = cssWidth / Math.max(1, baseRegion.width);
    const scaleY = cssHeight / Math.max(1, baseRegion.height);
    const regionX = (activeRegion.x - baseRegion.x) * scaleX;
    const regionY = (activeRegion.y - baseRegion.y) * scaleY;
    const regionW = activeRegion.width * scaleX;
    const regionH = activeRegion.height * scaleY;
    const regionCenterX = regionX + regionW / 2;
    const regionCenterY = regionY + regionH / 2;

    ctx.save();
    ctx.globalAlpha = Math.min(1, Math.max(0, overlayOpacity));

    // Full mask veil matching real Clickey overlay
    const maskAlpha = Math.min(Math.max(config.overlay.alpha, 0), 255) / 255;
    ctx.fillStyle = withAlpha(
      config.overlay.maskColor,
      maskAlpha,
      "rgba(0, 0, 0, 0.47)",
    );
    ctx.fillRect(0, 0, cssWidth, cssHeight);

    // Subtle illumination inside the active narrowed region when cropped
    const isCropped =
      activeRegion.width < baseRegion.width * 0.99 ||
      activeRegion.height < baseRegion.height * 0.99;
    if (isCropped) {
      ctx.fillStyle = withAlpha(
        config.overlay.lineColor,
        0.075,
        "rgba(255, 255, 255, 0.075)",
      );
      ctx.fillRect(regionX, regionY, regionW, regionH);
    }

    const display = getDisplayGrid(config, runtime, step);
    const cellW = regionW / Math.max(1, display.cols);
    const cellH = regionH / Math.max(1, display.rows);
    const lineWidth = Math.max(1, config.overlay.lineWidthPx);

    if (config.overlay.showGrid) {
      // Inner grid lines slightly softer, outer region border crisp
      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        0.52,
        "rgba(255, 255, 255, 0.52)",
      );
      ctx.lineWidth = lineWidth;

      ctx.beginPath();
      for (let col = 1; col < display.cols; col += 1) {
        const x = Math.round(regionX + col * cellW) + 0.5;
        ctx.moveTo(x, regionY);
        ctx.lineTo(x, regionY + regionH);
      }
      for (let row = 1; row < display.rows; row += 1) {
        const y = Math.round(regionY + row * cellH) + 0.5;
        ctx.moveTo(regionX, y);
        ctx.lineTo(regionX + regionW, y);
      }
      ctx.stroke();

      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        isCropped ? 0.96 : 0.78,
        "rgba(255, 255, 255, 0.9)",
      );
      ctx.lineWidth = isCropped ? Math.max(1.5, lineWidth + 0.5) : lineWidth;
      ctx.strokeRect(
        Math.round(regionX) + 0.5,
        Math.round(regionY) + 0.5,
        Math.max(1, Math.round(regionW) - 1),
        Math.max(1, Math.round(regionH) - 1),
      );
    }

    if (config.overlay.showDiagonals) {
      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        0.55,
        "rgba(255, 255, 255, 0.55)",
      );
      ctx.lineWidth = lineWidth;
      ctx.beginPath();
      ctx.moveTo(regionX, regionY);
      ctx.lineTo(regionX + regionW, regionY + regionH);
      ctx.moveTo(regionX + regionW, regionY);
      ctx.lineTo(regionX, regionY + regionH);
      ctx.stroke();
    }

    // Center reticle for Space direct execution / nudging clarity
    if (showCenterReticle && isCropped) {
      ctx.save();
      ctx.fillStyle = withAlpha(
        config.overlay.lineColor,
        0.92,
        "rgba(255, 255, 255, 0.92)",
      );
      ctx.strokeStyle = withAlpha(
        config.overlay.maskColor,
        0.7,
        "rgba(0, 0, 0, 0.7)",
      );
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(regionCenterX, regionCenterY, 3, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.restore();
    }

    // Two-phase drag dashed preview line matching real overlay/+page.svelte
    if (activeAction === "drag" && dragStartPoint) {
      const startX = (dragStartPoint.x - baseRegion.x) * scaleX;
      const startY = (dragStartPoint.y - baseRegion.y) * scaleY;

      ctx.save();
      ctx.setLineDash([8, 6]);
      ctx.lineWidth = Math.max(1.75, lineWidth + 0.75);
      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        0.82,
        "rgba(255, 255, 255, 0.82)",
      );
      ctx.beginPath();
      ctx.moveTo(startX, startY);
      ctx.lineTo(regionCenterX, regionCenterY);
      ctx.stroke();
      ctx.setLineDash([]);

      ctx.fillStyle = withAlpha(
        config.overlay.textColor,
        0.95,
        "rgba(255, 255, 255, 0.95)",
      );
      ctx.strokeStyle = withAlpha(
        config.overlay.maskColor,
        0.7,
        "rgba(0, 0, 0, 0.7)",
      );
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(startX, startY, 6, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(regionCenterX, regionCenterY, 5.5, 0, Math.PI * 2);
      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        0.94,
        "rgba(255, 255, 255, 0.94)",
      );
      ctx.stroke();
      ctx.restore();
    }

    // Key labels
    const baseFontPx = resolveLayerFontSize(config, runtime);
    const responsiveRatio = Math.max(0.58, Math.min(1.15, cssWidth / 1080));
    const maxCellFit = Math.max(
      8,
      Math.min(
        cellH * 0.62,
        cellW * (display.keys[0]?.length > 1 ? 0.44 : 0.68),
      ),
    );
    const fontPx = Math.max(
      8.5,
      Math.min(maxCellFit, baseFontPx * responsiveRatio * fontScale),
    );

    ctx.fillStyle = config.overlay.textColor;
    ctx.font = `700 ${fontPx.toFixed(1)}px -apple-system, BlinkMacSystemFont, "SF Pro Text", "Inter", "Segoe UI", sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    if (isLightHex(config.overlay.maskColor)) {
      ctx.shadowColor = "rgba(255, 255, 255, 0.72)";
      ctx.shadowBlur = 2;
    } else {
      ctx.shadowColor = "rgba(0, 0, 0, 0.62)";
      ctx.shadowBlur = 4;
    }

    for (let index = 0; index < display.keys.length; index += 1) {
      const row = Math.floor(index / display.cols);
      const col = index % display.cols;
      if (row >= display.rows) {
        break;
      }
      const x = regionX + (col + 0.5) * cellW;
      const y = regionY + (row + 0.5) * cellH;
      ctx.fillText(display.keys[index], x, y);
    }

    // Centered action pill matching real Clickey overlay
    if (actionHintText && actionHintOpacity > 0.01) {
      ctx.save();
      ctx.shadowBlur = 0;
      ctx.globalAlpha = Math.min(
        1,
        Math.max(0, overlayOpacity * actionHintOpacity),
      );
      const pillFontPx = Math.max(15, Math.min(26, cssWidth * 0.024));
      ctx.font = `700 ${pillFontPx.toFixed(1)}px -apple-system, BlinkMacSystemFont, "SF Pro Display", "Inter", "PingFang SC", sans-serif`;
      const textWidth = ctx.measureText(actionHintText).width;
      const pillW = textWidth + 36;
      const pillH = pillFontPx + 22;
      const pillX = (cssWidth - pillW) / 2;
      const pillY = (cssHeight - pillH) / 2;

      const lightMask = isLightHex(config.overlay.maskColor);
      ctx.beginPath();
      ctx.roundRect(pillX, pillY, pillW, pillH, pillH / 2);
      ctx.fillStyle = withAlpha(
        config.overlay.maskColor,
        lightMask ? 0.88 : 0.56,
        "rgba(0, 0, 0, 0.56)",
      );
      ctx.fill();
      ctx.strokeStyle = withAlpha(
        config.overlay.lineColor,
        lightMask ? 0.42 : 0.24,
        "rgba(255, 255, 255, 0.24)",
      );
      ctx.lineWidth = 1;
      ctx.stroke();

      ctx.fillStyle = withAlpha(
        config.overlay.textColor,
        0.96,
        "rgba(255, 255, 255, 0.96)",
      );
      ctx.fillText(actionHintText, cssWidth / 2, cssHeight / 2 + 0.5);
      ctx.restore();
    }

    ctx.restore();
  }

  $effect(() => {
    void config;
    void runtime;
    void baseRegion;
    void displayRegion;
    void activeAction;
    void dragStartPoint;
    void actionHintText;
    void actionHintOpacity;
    void overlayOpacity;
    void showCenterReticle;
    void fontScale;
    void canvasWidth;
    void canvasHeight;
    draw();
  });

  $effect(() => {
    if (!canvas || typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) {
        return;
      }
      canvasWidth = entry.contentRect.width;
      canvasHeight = entry.contentRect.height;
    });
    observer.observe(canvas);
    return () => observer.disconnect();
  });
</script>

<canvas
  bind:this={canvas}
  class="pointer-events-none absolute inset-0 h-full w-full block"
  aria-hidden="true"
></canvas>
