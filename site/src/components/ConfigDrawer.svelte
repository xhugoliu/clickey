<script lang="ts">
  import type { AppConfig } from "$lib/core";
  import { PALETTES, type LayerPresetId, type PaletteId } from "../lib/presets";
  import { translate, type SiteLocale, type SiteMessageKey } from "../lib/i18n";

  let {
    locale,
    config,
    preset,
    palette,
    onSelectPreset,
    onSelectPalette,
    onChangeAlpha,
    onToggleGrid,
    onToggleDiagonals,
    onToggleSmoothMove,
    onReset,
  } = $props<{
    locale: SiteLocale;
    config: AppConfig;
    preset: LayerPresetId;
    palette: PaletteId;
    onSelectPreset: (preset: LayerPresetId) => void;
    onSelectPalette: (palette: PaletteId) => void;
    onChangeAlpha: (alpha: number) => void;
    onToggleGrid: (value: boolean) => void;
    onToggleDiagonals: (value: boolean) => void;
    onToggleSmoothMove: (value: boolean) => void;
    onReset: () => void;
  }>();

  const t = (key: SiteMessageKey) => translate(locale, key);

  const presetItems: Array<{
    id: LayerPresetId;
    titleKey: SiteMessageKey;
    descKey: SiteMessageKey;
  }> = [
    {
      id: "default",
      titleKey: "config.preset.default",
      descKey: "config.preset.defaultDesc",
    },
    {
      id: "grid3x3",
      titleKey: "config.preset.grid3x3",
      descKey: "config.preset.grid3x3Desc",
    },
    {
      id: "compact",
      titleKey: "config.preset.compact",
      descKey: "config.preset.compactDesc",
    },
  ];

  const paletteKeys: Record<PaletteId, SiteMessageKey> = {
    classic: "config.palette.classic",
    paper: "config.palette.paper",
    graphite: "config.palette.graphite",
  };
</script>

<div class="site-frame-soft rounded-[4px] p-4 sm:p-5">
  <div
    class="flex items-center justify-between gap-3 border-b border-[var(--line)] pb-3"
  >
    <h3
      class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[var(--ink-secondary)]"
    >
      {t("config.title")}
    </h3>
    <button
      type="button"
      class="site-link cursor-pointer border-0 bg-transparent p-0"
      onclick={onReset}
    >
      {t("config.reset")}
    </button>
  </div>

  <div class="mt-4 grid gap-5 lg:grid-cols-3">
    <!-- Layer Preset -->
    <div class="space-y-2">
      <div
        class="font-mono text-[10px] uppercase tracking-[0.1em] text-[var(--ink-quiet)]"
      >
        {t("config.presetLabel")}
      </div>
      <div class="grid gap-1.5">
        {#each presetItems as item (item.id)}
          <button
            type="button"
            class="rounded-[4px] border px-3 py-2 text-left transition {preset ===
            item.id
              ? 'border-[#666666] bg-[var(--surface-card)]'
              : 'border-[var(--line)] bg-transparent hover:border-[var(--line-strong)]'}"
            onclick={() => onSelectPreset(item.id)}
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-medium text-[var(--ink)]">
                {t(item.titleKey)}
              </span>
              {#if preset === item.id}
                <span class="h-1.5 w-1.5 rounded-full bg-[#444444]"></span>
              {/if}
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--ink-quiet)]">
              {t(item.descKey)}
            </p>
          </button>
        {/each}
      </div>
    </div>

    <!-- Palette + Opacity -->
    <div class="space-y-4">
      <div class="space-y-2">
        <div
          class="font-mono text-[10px] uppercase tracking-[0.1em] text-[var(--ink-quiet)]"
        >
          {t("config.paletteLabel")}
        </div>
        <div class="grid grid-cols-3 gap-1.5">
          {#each PALETTES as item (item.id)}
            <button
              type="button"
              class="flex flex-col items-center gap-1.5 rounded-[4px] border px-2 py-2 text-center transition {palette ===
              item.id
                ? 'border-[#666666] bg-[var(--surface-card)]'
                : 'border-[var(--line)] bg-transparent hover:border-[var(--line-strong)]'}"
              onclick={() => onSelectPalette(item.id)}
            >
              <span
                class="flex h-5 w-8 items-center justify-center rounded-[2px] border font-mono text-[10px] font-semibold"
                style={`background:${item.maskColor};border-color:${item.lineColor};color:${item.textColor};`}
              >
                QY
              </span>
              <span
                class="text-[11px] leading-tight text-[var(--ink-secondary)]"
              >
                {t(paletteKeys[item.id])}
              </span>
            </button>
          {/each}
        </div>
      </div>

      <label class="block space-y-1">
        <div class="flex items-center justify-between text-xs">
          <span class="text-[var(--ink-secondary)]">
            {t("config.alphaLabel")}
          </span>
          <span class="font-mono text-[11px] text-[var(--ink-quiet)]">
            {Math.round((config.overlay.alpha / 255) * 100)}%
          </span>
        </div>
        <input
          type="range"
          min="45"
          max="225"
          step="5"
          value={config.overlay.alpha}
          oninput={(event) =>
            onChangeAlpha(
              Number((event.currentTarget as HTMLInputElement).value),
            )}
          class="site-range"
        />
      </label>
    </div>

    <!-- Toggles -->
    <div class="space-y-1.5">
      <div
        class="mb-2 font-mono text-[10px] uppercase tracking-[0.1em] text-[var(--ink-quiet)]"
      >
        {t("config.optionsLabel")}
      </div>

      <label
        class="flex cursor-pointer items-center justify-between rounded-[4px] border border-[var(--line)] bg-[var(--surface-card)] px-3 py-2"
      >
        <span class="text-xs text-[var(--ink-secondary)]">
          {t("config.showGrid")}
        </span>
        <input
          type="checkbox"
          checked={config.overlay.showGrid}
          onchange={(event) =>
            onToggleGrid((event.currentTarget as HTMLInputElement).checked)}
          class="h-3.5 w-3.5 accent-[#444444]"
        />
      </label>

      <label
        class="flex cursor-pointer items-center justify-between rounded-[4px] border border-[var(--line)] bg-[var(--surface-card)] px-3 py-2"
      >
        <span class="text-xs text-[var(--ink-secondary)]">
          {t("config.showDiagonals")}
        </span>
        <input
          type="checkbox"
          checked={config.overlay.showDiagonals}
          onchange={(event) =>
            onToggleDiagonals(
              (event.currentTarget as HTMLInputElement).checked,
            )}
          class="h-3.5 w-3.5 accent-[#444444]"
        />
      </label>

      <label
        class="flex cursor-pointer items-center justify-between rounded-[4px] border border-[var(--line)] bg-[var(--surface-card)] px-3 py-2"
      >
        <span class="text-xs text-[var(--ink-secondary)]">
          {t("config.smoothMove")}
        </span>
        <input
          type="checkbox"
          checked={config.mouse.smoothMove}
          onchange={(event) =>
            onToggleSmoothMove(
              (event.currentTarget as HTMLInputElement).checked,
            )}
          class="h-3.5 w-3.5 accent-[#444444]"
        />
      </label>
    </div>
  </div>
</div>
