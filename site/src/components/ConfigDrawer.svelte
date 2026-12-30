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
    midnight: "config.palette.midnight",
    amber: "config.palette.amber",
  };
</script>

<div class="site-card-flat rounded-xl p-4 sm:p-5">
  <div
    class="flex items-center justify-between gap-3 pb-3 border-b border-[var(--site-border)]"
  >
    <h3 class="text-sm font-semibold tracking-tight">{t("config.title")}</h3>
    <button type="button" class="site-btn h-7 px-2.5 text-xs" onclick={onReset}>
      {t("config.reset")}
    </button>
  </div>

  <div class="mt-4 grid gap-5 lg:grid-cols-3">
    <!-- Layer Preset -->
    <div class="space-y-2">
      <div
        class="text-xs font-semibold uppercase tracking-wider text-[var(--site-text-muted)]"
      >
        {t("config.presetLabel")}
      </div>
      <div class="grid gap-2">
        {#each presetItems as item (item.id)}
          <button
            type="button"
            class="rounded-lg border px-3 py-2 text-left transition {preset ===
            item.id
              ? 'border-[var(--site-accent)] bg-[var(--site-bg-subtle)]'
              : 'border-[var(--site-border)] hover:border-[var(--site-border-strong)]'}"
            onclick={() => onSelectPreset(item.id)}
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-semibold">{t(item.titleKey)}</span>
              {#if preset === item.id}
                <span class="h-2 w-2 rounded-full bg-[var(--site-accent)]"
                ></span>
              {/if}
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--site-text-muted)]">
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
          class="text-xs font-semibold uppercase tracking-wider text-[var(--site-text-muted)]"
        >
          {t("config.paletteLabel")}
        </div>
        <div class="grid grid-cols-3 gap-2">
          {#each PALETTES as item (item.id)}
            <button
              type="button"
              class="flex flex-col items-center gap-1.5 rounded-lg border px-2 py-2 text-center transition {palette ===
              item.id
                ? 'border-[var(--site-accent)] bg-[var(--site-bg-subtle)]'
                : 'border-[var(--site-border)] hover:border-[var(--site-border-strong)]'}"
              onclick={() => onSelectPalette(item.id)}
            >
              <span
                class="flex h-5 w-8 items-center justify-center rounded border text-[10px] font-bold"
                style={`background:${item.maskColor};border-color:${item.lineColor};color:${item.textColor};`}
              >
                QY
              </span>
              <span class="text-[11px] font-medium leading-tight">
                {t(paletteKeys[item.id])}
              </span>
            </button>
          {/each}
        </div>
      </div>

      <label class="block space-y-1.5">
        <div class="flex items-center justify-between text-xs">
          <span class="font-medium text-[var(--site-text-secondary)]">
            {t("config.alphaLabel")}
          </span>
          <span class="font-mono text-[var(--site-text-muted)]">
            {Math.round((config.overlay.alpha / 255) * 100)}%
          </span>
        </div>
        <input
          type="range"
          min="45"
          max="220"
          step="5"
          value={config.overlay.alpha}
          oninput={(event) =>
            onChangeAlpha(
              Number((event.currentTarget as HTMLInputElement).value),
            )}
          class="site-range h-1.5 w-full cursor-pointer"
        />
      </label>
    </div>

    <!-- Toggles -->
    <div class="space-y-2.5">
      <div
        class="text-xs font-semibold uppercase tracking-wider text-[var(--site-text-muted)]"
      >
        {t("config.optionsLabel")}
      </div>

      <label
        class="flex cursor-pointer items-center justify-between rounded-lg border border-[var(--site-border)] px-3 py-2.5"
      >
        <span class="text-xs font-medium">{t("config.showGrid")}</span>
        <input
          type="checkbox"
          checked={config.overlay.showGrid}
          onchange={(event) =>
            onToggleGrid((event.currentTarget as HTMLInputElement).checked)}
          class="h-4 w-4 accent-[var(--site-accent)]"
        />
      </label>

      <label
        class="flex cursor-pointer items-center justify-between rounded-lg border border-[var(--site-border)] px-3 py-2.5"
      >
        <span class="text-xs font-medium">{t("config.showDiagonals")}</span>
        <input
          type="checkbox"
          checked={config.overlay.showDiagonals}
          onchange={(event) =>
            onToggleDiagonals(
              (event.currentTarget as HTMLInputElement).checked,
            )}
          class="h-4 w-4 accent-[var(--site-accent)]"
        />
      </label>

      <label
        class="flex cursor-pointer items-center justify-between rounded-lg border border-[var(--site-border)] px-3 py-2.5"
      >
        <span class="text-xs font-medium">{t("config.smoothMove")}</span>
        <input
          type="checkbox"
          checked={config.mouse.smoothMove}
          onchange={(event) =>
            onToggleSmoothMove(
              (event.currentTarget as HTMLInputElement).checked,
            )}
          class="h-4 w-4 accent-[var(--site-accent)]"
        />
      </label>
    </div>
  </div>
</div>
