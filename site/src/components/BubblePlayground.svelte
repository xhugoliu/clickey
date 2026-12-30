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
      }, 520);
      return;
    }

    if (result.state.done) {
      outcome = "cancel";
      clearNextTimer();
      nextTimer = setTimeout(() => {
        nextTimer = null;
        startRound(hasFocus);
      }, 360);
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
    <div class="flex flex-wrap items-center gap-2 text-xs">
      <div
        class="flex items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5"
      >
        <span class="text-[var(--site-text-muted)]"
          >{t("playground.stat.hits")}</span
        >
        <span class="font-mono font-bold">{hits}</span>
      </div>
      <div
        class="flex items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5"
      >
        <span class="text-[var(--site-text-muted)]"
          >{t("playground.stat.accuracy")}</span
        >
        <span class="font-mono font-bold">
          {accuracy === null ? "—" : `${accuracy}%`}
        </span>
      </div>
      <div
        class="flex items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5"
      >
        <span class="text-[var(--site-text-muted)]"
          >{t("playground.stat.streak")}</span
        >
        <span class="font-mono font-bold">{streak}</span>
      </div>
      <div
        class="flex items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5"
      >
        <span class="text-[var(--site-text-muted)]"
          >{t("playground.stat.avg")}</span
        >
        <span class="font-mono font-bold">
          {avgMs === null ? "—" : `${(avgMs / 1000).toFixed(2)}s`}
        </span>
      </div>
      {#if bestHitMs !== null}
        <div
          class="hidden sm:flex items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5"
        >
          <span class="text-[var(--site-text-muted)]"
            >{t("playground.stat.best")}</span
          >
          <span class="font-mono font-bold"
            >{(bestHitMs / 1000).toFixed(2)}s</span
          >
        </div>
      {/if}
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <label
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-2.5 py-1.5 text-xs font-medium"
      >
        <input
          type="checkbox"
          bind:checked={showHints}
          class="h-3.5 w-3.5 accent-[var(--site-accent)]"
        />
        <span>{t("playground.showHints")}</span>
      </label>
      <button
        type="button"
        class="site-btn h-8 px-2.5 text-xs"
        onclick={() => startRound(true)}
      >
        {t("playground.nextTarget")}
      </button>
      <button
        type="button"
        class="site-btn h-8 px-2.5 text-xs"
        onclick={resetStats}
      >
        {t("playground.resetStats")}
      </button>
    </div>
  </div>

  <!-- 16:9 Interactive Playground Board -->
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
    class="relative aspect-[16/9] w-full select-none overflow-hidden rounded-2xl border transition outline-none {hasFocus
      ? 'border-[var(--site-accent)] ring-4 ring-[var(--site-ring)]'
      : 'border-[var(--site-border)]'}"
    style="background: radial-gradient(circle at 25% 20%, #262936 0%, #151720 55%, #0e1017 100%);"
  >
    <!-- Subtle geometric wallpaper dots -->
    <div
      class="pointer-events-none absolute inset-0 opacity-25"
      style="background-image: radial-gradient(rgba(255,255,255,0.22) 1px, transparent 1px); background-size: 28px 28px;"
    ></div>

    <!-- Target Bubble -->
    {#if challenge}
      <div
        class="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white transition-all duration-150"
        style={`${bubblePositionStyle(challenge)}background:${
          outcome === "success"
            ? "rgba(34, 197, 94, 0.94)"
            : outcome === "miss"
              ? "rgba(244, 63, 94, 0.9)"
              : "rgba(251, 191, 36, 0.95)"
        };box-shadow:${
          outcome === "success"
            ? "0 0 0 10px rgba(34, 197, 94, 0.25), 0 0 28px rgba(34, 197, 94, 0.55)"
            : outcome === "miss"
              ? "0 0 0 10px rgba(244, 63, 94, 0.22)"
              : "0 0 0 8px rgba(245, 158, 11, 0.24), 0 8px 24px rgba(0, 0, 0, 0.45)"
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
        class="pointer-events-none absolute z-20 h-4 w-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-lg"
        style={`${landingStyle(landingPoint)}background:${
          outcome === "success" ? "#22c55e" : "#f43f5e"
        };`}
      ></div>
    {/if}

    <!-- Click-to-focus / Result Banner -->
    {#if !hasFocus || outcome !== "ready"}
      <div
        class="pointer-events-none absolute inset-0 z-30 flex items-center justify-center"
      >
        <div
          class="rounded-xl border px-5 py-3 text-sm font-semibold text-white backdrop-blur-md shadow-2xl"
          style={outcome === "success"
            ? "background: rgba(22, 163, 74, 0.82); border-color: rgba(134, 239, 172, 0.5);"
            : outcome === "miss"
              ? "background: rgba(225, 29, 72, 0.82); border-color: rgba(253, 164, 175, 0.5);"
              : "background: rgba(15, 15, 20, 0.78); border-color: rgba(255, 255, 255, 0.18);"}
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
    class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-3.5 py-2.5 text-xs"
  >
    <div class="flex items-center gap-2">
      <span
        class="h-2 w-2 rounded-full {hasFocus
          ? 'bg-emerald-500'
          : 'bg-zinc-400'}"
      ></span>
      <span class="text-[var(--site-text-secondary)]">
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
          class="flex items-center gap-1.5 pl-2 border-l border-[var(--site-border)]"
        >
          <span class="text-[var(--site-text-muted)]">
            {t("playground.hintKeysLabel")}:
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
