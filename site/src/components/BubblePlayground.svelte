<script lang="ts">
  import { untrack } from "svelte";
  import { applyKey, createInitialState } from "$lib/core";
  import type { AppConfig, Point, RuntimeState } from "$lib/core";
  import {
    PLAYGROUND_REGION,
    createPlaygroundChallenge,
    isBubbleHit,
    type PlaygroundChallenge,
  } from "$lib/features/settings/playground";
  import OverlayCanvas from "./OverlayCanvas.svelte";
  import { translate, type SiteLocale, type SiteMessageKey } from "../lib/i18n";

  type RoundOutcome = "ready" | "success" | "miss" | "cancel";

  let { locale, config } = $props<{
    locale: SiteLocale;
    config: AppConfig;
  }>();

  const t = (key: SiteMessageKey) => translate(locale, key);

  let challenge = $state<PlaygroundChallenge | null>(null);
  let runtime = $state<RuntimeState | null>(null);
  let outcome = $state<RoundOutcome>("ready");
  let hasFocus = $state(false);
  let showHints = $state(true);
  let pressedKeys = $state<string[]>([]);
  let landingPoint = $state<Point | null>(null);
  let roundStartAt = $state<number | null>(null);

  let hits = $state(0);
  let attempts = $state(0);
  let streak = $state(0);
  let totalHitMs = $state(0);
  let bestHitMs = $state<number | null>(null);

  let boardEl: HTMLDivElement | null = null;
  let nextTimer: ReturnType<typeof setTimeout> | null = null;

  const accuracy = $derived(
    attempts > 0 ? Math.round((hits / attempts) * 100) : null,
  );
  const avgMs = $derived(hits > 0 ? Math.round(totalHitMs / hits) : null);

  function clearNextTimer() {
    if (nextTimer) {
      clearTimeout(nextTimer);
      nextTimer = null;
    }
  }

  function formatKeyChip(key: string): string {
    if (key === " ") {
      return "Space";
    }
    if (key === "ArrowLeft") return "←";
    if (key === "ArrowRight") return "→";
    if (key === "ArrowUp") return "↑";
    if (key === "ArrowDown") return "↓";
    return key.length === 1 ? key.toUpperCase() : key;
  }

  function startRound(keepFocus = hasFocus) {
    clearNextTimer();
    try {
      challenge = createPlaygroundChallenge(config);
      runtime = createInitialState(config, PLAYGROUND_REGION);
      outcome = "ready";
      pressedKeys = [];
      landingPoint = null;
      roundStartAt = null;
      if (keepFocus) {
        queueMicrotask(() => boardEl?.focus());
      }
    } catch {
      challenge = null;
      runtime = null;
    }
  }

  function resetStats() {
    hits = 0;
    attempts = 0;
    streak = 0;
    totalHitMs = 0;
    bestHitMs = null;
    startRound(hasFocus);
  }

  function handleBoardClick() {
    if (!challenge || outcome === "cancel") {
      startRound(true);
      return;
    }
    boardEl?.focus();
  }

  function handleKeydown(event: KeyboardEvent) {
    if (!challenge || !runtime) {
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    if (outcome === "success" || outcome === "miss") {
      event.preventDefault();
      return;
    }

    event.preventDefault();
    event.stopPropagation();

    const result = applyKey(config, runtime, event.key);
    if (!result.didAdvance) {
      return;
    }

    if (roundStartAt === null) {
      roundStartAt = performance.now();
    }

    pressedKeys = [...pressedKeys.slice(-7), formatKeyChip(event.key)];
    runtime = result.state;

    if (result.clickPoint) {
      landingPoint = result.clickPoint;
      attempts += 1;
      const hit = isBubbleHit(challenge, result.clickPoint);
      if (hit) {
        const elapsed =
          roundStartAt !== null
            ? Math.max(80, Math.round(performance.now() - roundStartAt))
            : 400;
        hits += 1;
        streak += 1;
        totalHitMs += elapsed;
        bestHitMs = bestHitMs === null ? elapsed : Math.min(bestHitMs, elapsed);
        outcome = "success";
      } else {
        streak = 0;
        outcome = "miss";
      }

      clearNextTimer();
      nextTimer = setTimeout(() => {
        nextTimer = null;
        startRound(hasFocus);
      }, 460);
      return;
    }

    if (result.state.done) {
      outcome = "cancel";
      clearNextTimer();
      nextTimer = setTimeout(() => {
        nextTimer = null;
        startRound(hasFocus);
      }, 320);
    }
  }

  $effect(() => {
    void config;
    untrack(() => startRound(false));
  });

  $effect(() => {
    return () => clearNextTimer();
  });

  function bubblePositionStyle(target: PlaygroundChallenge): string {
    const left = (target.clickPoint.x / PLAYGROUND_REGION.width) * 100;
    const top = (target.clickPoint.y / PLAYGROUND_REGION.height) * 100;
    const width = (target.bubbleRadiusPx * 2 * 100) / PLAYGROUND_REGION.width;
    const height = (target.bubbleRadiusPx * 2 * 100) / PLAYGROUND_REGION.height;
    return `left:${left}%;top:${top}%;width:${width}%;height:${height}%;`;
  }

  function landingStyle(pt: Point): string {
    const left = (pt.x / PLAYGROUND_REGION.width) * 100;
    const top = (pt.y / PLAYGROUND_REGION.height) * 100;
    return `left:${left}%;top:${top}%;`;
  }
</script>

<div class="space-y-3">
  <!-- Metrics + Controls Bar -->
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div
      class="flex flex-wrap items-center gap-x-4 gap-y-1 font-mono text-[11px]"
    >
      <div class="flex items-center gap-1.5">
        <span class="text-[var(--ink-quiet)]">{t("playground.stat.hits")}</span>
        <span class="font-semibold text-[var(--ink)]">{hits}</span>
      </div>
      <div class="flex items-center gap-1.5">
        <span class="text-[var(--ink-quiet)]"
          >{t("playground.stat.accuracy")}</span
        >
        <span class="font-semibold text-[var(--ink)]">
          {accuracy === null ? "—" : `${accuracy}%`}
        </span>
      </div>
      <div class="flex items-center gap-1.5">
        <span class="text-[var(--ink-quiet)]"
          >{t("playground.stat.streak")}</span
        >
        <span class="font-semibold text-[var(--ink)]">{streak}</span>
      </div>
      <div class="flex items-center gap-1.5">
        <span class="text-[var(--ink-quiet)]">{t("playground.stat.avg")}</span>
        <span class="font-semibold text-[var(--ink)]">
          {avgMs === null ? "—" : `${(avgMs / 1000).toFixed(2)}s`}
        </span>
      </div>
      {#if bestHitMs !== null}
        <div class="hidden sm:flex items-center gap-1.5">
          <span class="text-[var(--ink-quiet)]"
            >{t("playground.stat.best")}</span
          >
          <span class="font-semibold text-[var(--ink)]">
            {(bestHitMs / 1000).toFixed(2)}s
          </span>
        </div>
      {/if}
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <label
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-[4px] border border-[var(--line)] bg-[var(--surface)] px-2.5 py-1 text-[11px] text-[var(--ink-secondary)]"
      >
        <input
          type="checkbox"
          bind:checked={showHints}
          class="h-3.5 w-3.5 accent-[#444444]"
        />
        <span>{t("playground.showHints")}</span>
      </label>
      <button
        type="button"
        class="site-btn h-7 px-2.5 text-[11px]"
        onclick={() => startRound(true)}
      >
        {t("playground.nextTarget")}
      </button>
      <button
        type="button"
        class="site-btn h-7 px-2.5 text-[11px]"
        onclick={resetStats}
      >
        {t("playground.resetStats")}
      </button>
    </div>
  </div>

  <!-- 16:9 Light Architectural Playground Board -->
  <div
    bind:this={boardEl}
    role="button"
    tabindex="0"
    aria-label={t("playground.title")}
    onclick={handleBoardClick}
    onfocus={() => {
      hasFocus = true;
    }}
    onblur={() => {
      hasFocus = false;
    }}
    onkeydown={handleKeydown}
    class="relative aspect-[16/9] w-full select-none overflow-hidden rounded-[4px] border transition outline-none {hasFocus
      ? 'border-[#666666] ring-2 ring-[var(--ring)]'
      : 'border-[var(--line)]'}"
    style="background:#eaeaea;"
  >
    <!-- Subtle drafting paper grid -->
    <div
      class="pointer-events-none absolute inset-0"
      style="background-image:linear-gradient(to right, rgba(0,0,0,0.04) 1px, transparent 1px), linear-gradient(to bottom, rgba(0,0,0,0.04) 1px, transparent 1px);background-size:40px 40px;"
    ></div>

    <!-- Target Bubble -->
    {#if challenge}
      <div
        class="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white transition-all duration-150"
        style={`${bubblePositionStyle(challenge)}background:${
          outcome === "success"
            ? "#2d7a53"
            : outcome === "miss"
              ? "#c2414b"
              : "#e59a1a"
        };box-shadow:${
          outcome === "success"
            ? "0 0 0 8px rgba(45, 122, 83, 0.22)"
            : outcome === "miss"
              ? "0 0 0 8px rgba(194, 65, 75, 0.22)"
              : "0 0 0 7px rgba(229, 154, 26, 0.22)"
        };`}
      ></div>
    {/if}

    <!-- Real Core Engine Canvas Overlay -->
    <OverlayCanvas
      {config}
      {runtime}
      baseRegion={PLAYGROUND_REGION}
      showCenterReticle={true}
      fontScale={0.95}
    />

    <!-- Landing Click Marker -->
    {#if landingPoint}
      <div
        class="pointer-events-none absolute z-20 h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow"
        style={`${landingStyle(landingPoint)}background:${
          outcome === "success" ? "#2d7a53" : "#c2414b"
        };`}
      ></div>
    {/if}

    <!-- Click-to-focus / Result Banner -->
    {#if !hasFocus || outcome !== "ready"}
      <div
        class="pointer-events-none absolute inset-0 z-30 flex items-center justify-center"
      >
        <div
          class="rounded-[4px] border px-4 py-2 text-xs font-medium tracking-wide shadow-sm backdrop-blur-md"
          style={outcome === "success"
            ? "background:rgba(247,247,247,0.94);border-color:#2d7a53;color:#225c3e;"
            : outcome === "miss"
              ? "background:rgba(247,247,247,0.94);border-color:#c2414b;color:#992e36;"
              : "background:rgba(247,247,247,0.92);border-color:#bbbbbb;color:#2c2c2c;"}
        >
          {#if outcome === "success"}
            {t("playground.hit")}
          {:else if outcome === "miss"}
            {t("playground.miss")}
          {:else if outcome === "cancel"}
            {t("playground.cancel")}
          {:else}
            {t("playground.clickToFocus")}
          {/if}
        </div>
      </div>
    {/if}
  </div>

  <!-- Keystroke Trail + Target Hint Strip -->
  <div
    class="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--line-soft)] pt-2.5 text-xs"
  >
    <div class="flex items-center gap-2">
      <span
        class="h-1.5 w-1.5 rounded-full {hasFocus
          ? 'bg-[#333333]'
          : 'bg-[#b5b5b5]'}"
      ></span>
      <span class="text-[var(--ink-secondary)]">
        {hasFocus ? t("playground.listening") : t("playground.clickToFocus")}
      </span>
    </div>

    <div class="flex flex-wrap items-center gap-3">
      {#if pressedKeys.length > 0}
        <div class="flex items-center gap-1">
          {#each pressedKeys as key, idx (idx)}
            <kbd class="site-kbd">{key}</kbd>
          {/each}
        </div>
      {/if}

      {#if showHints && challenge}
        <div
          class="flex items-center gap-1.5 border-l border-[var(--line)] pl-2.5"
        >
          <span class="font-mono text-[11px] text-[var(--ink-quiet)]">
            {t("playground.hintKeysLabel")}
          </span>
          {#each challenge.keys as key, idx (idx)}
            <kbd
              class="site-kbd {idx < pressedKeys.length ? 'opacity-40' : ''}"
            >
              {formatKeyChip(key)}
            </kbd>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>
