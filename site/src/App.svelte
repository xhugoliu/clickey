<script lang="ts">
  import type { AppConfig } from "$lib/core";
  import DesktopSandbox from "./components/DesktopSandbox.svelte";
  import BubblePlayground from "./components/BubblePlayground.svelte";
  import ConfigDrawer from "./components/ConfigDrawer.svelte";
  import {
    detectInitialLocale,
    translate,
    type SiteLocale,
    type SiteMessageKey,
  } from "./lib/i18n";
  import {
    applyPaletteToConfig,
    applyPresetToConfig,
    cloneConfig,
    createBaseSiteConfig,
    type LayerPresetId,
    type PaletteId,
  } from "./lib/presets";

  type StageMode = "sandbox" | "playground";
  type ThemeMode = "light" | "dark";

  function detectInitialTheme(): ThemeMode {
    if (typeof window === "undefined") {
      return "dark";
    }
    const saved = window.localStorage.getItem("clickey-site-theme");
    if (saved === "light" || saved === "dark") {
      return saved;
    }
    return window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light";
  }

  let locale = $state<SiteLocale>(detectInitialLocale());
  let theme = $state<ThemeMode>(detectInitialTheme());
  let stageMode = $state<StageMode>("sandbox");
  let showConfig = $state(false);
  let preset = $state<LayerPresetId>("default");
  let palette = $state<PaletteId>("classic");
  let config = $state<AppConfig>(createBaseSiteConfig());
  let demoRunning = $state(false);
  let copiedBrew = $state(false);

  let sandboxRef = $state<DesktopSandbox | null>(null);
  let stageSectionEl: HTMLElement | null = null;

  const t = (key: SiteMessageKey, params?: Record<string, string | number>) =>
    translate(locale, key, params);

  const brewCommand = [
    "brew tap xhugoliu/tap",
    "brew trust xhugoliu/tap",
    "brew install --cask --no-quarantine xhugoliu/tap/clickey",
  ].join("\n");

  function toggleLocale() {
    locale = locale === "zh-CN" ? "en-US" : "zh-CN";
    window.localStorage.setItem("clickey-site-locale", locale);
    document.documentElement.lang = locale;
  }

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    window.localStorage.setItem("clickey-site-theme", theme);
  }

  function handleSelectPreset(nextPreset: LayerPresetId) {
    preset = nextPreset;
    config = applyPresetToConfig(config, nextPreset);
  }

  function handleSelectPalette(nextPalette: PaletteId) {
    palette = nextPalette;
    config = applyPaletteToConfig(config, nextPalette);
  }

  function handleChangeAlpha(alpha: number) {
    const next = cloneConfig(config);
    next.overlay.alpha = alpha;
    config = next;
  }

  function handleToggleGrid(value: boolean) {
    const next = cloneConfig(config);
    next.overlay.showGrid = value;
    config = next;
  }

  function handleToggleDiagonals(value: boolean) {
    const next = cloneConfig(config);
    next.overlay.showDiagonals = value;
    config = next;
  }

  function handleToggleSmoothMove(value: boolean) {
    const next = cloneConfig(config);
    next.mouse.smoothMove = value;
    config = next;
  }

  function handleResetConfig() {
    preset = "default";
    palette = "classic";
    config = createBaseSiteConfig();
  }

  function focusTryStage() {
    stageSectionEl?.scrollIntoView({ behavior: "smooth", block: "start" });
    if (stageMode === "sandbox") {
      setTimeout(() => sandboxRef?.activateOverlay(), 260);
    }
  }

  async function copyBrewCommand() {
    try {
      await navigator.clipboard.writeText(brewCommand);
      copiedBrew = true;
      setTimeout(() => {
        copiedBrew = false;
      }, 1800);
    } catch {
      copiedBrew = false;
    }
  }

  $effect(() => {
    document.documentElement.lang = locale;
    document.documentElement.dataset.theme = theme;
  });
</script>

<div class="site-shell" data-theme={theme}>
  <!-- Top Navbar -->
  <header
    class="sticky top-0 z-50 border-b border-[var(--site-border)] bg-[var(--site-bg)]/85 backdrop-blur-md"
  >
    <div
      class="mx-auto flex h-14 max-w-6xl items-center justify-between gap-4 px-4 sm:px-6"
    >
      <a href="#top" class="flex items-center gap-2.5 font-bold tracking-tight">
        <svg
          width="26"
          height="26"
          viewBox="0 0 512 512"
          fill="none"
          aria-hidden="true"
          class="rounded-md"
        >
          <rect x="16" y="16" width="480" height="480" rx="92" fill="#EDEDED" />
          <line
            x1="176"
            y1="88"
            x2="176"
            y2="424"
            stroke="#9A9A9A"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="336"
            y1="88"
            x2="336"
            y2="424"
            stroke="#9A9A9A"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="88"
            y1="176"
            x2="424"
            y2="176"
            stroke="#8C8C8C"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="88"
            y1="336"
            x2="424"
            y2="336"
            stroke="#8C8C8C"
            stroke-width="56"
            stroke-linecap="round"
          />
          <circle cx="256" cy="256" r="30" fill="#9A9A9A" />
        </svg>
        <span class="text-base">Clickey</span>
      </a>

      <nav class="flex items-center gap-1.5 sm:gap-2">
        <a
          href="#experience"
          class="hidden sm:inline-flex h-8 items-center rounded-lg px-2.5 text-xs font-semibold text-[var(--site-text-secondary)] hover:bg-[var(--site-bg-subtle)]"
        >
          {t("nav.try")}
        </a>
        <a
          href="#install"
          class="hidden sm:inline-flex h-8 items-center rounded-lg px-2.5 text-xs font-semibold text-[var(--site-text-secondary)] hover:bg-[var(--site-bg-subtle)]"
        >
          {t("nav.install")}
        </a>
        <button
          type="button"
          class="site-btn h-8 px-2.5 text-xs"
          onclick={toggleLocale}
        >
          {locale === "zh-CN" ? "EN" : "中文"}
        </button>
        <button
          type="button"
          class="site-btn h-8 w-8 text-xs"
          aria-label="Toggle theme"
          onclick={toggleTheme}
        >
          {theme === "dark" ? "☀" : "☾"}
        </button>
        <a
          href="https://github.com/xhugoliu/clickey"
          target="_blank"
          rel="noreferrer"
          class="site-btn h-8 px-3 text-xs"
        >
          {t("nav.github")}
        </a>
      </nav>
    </div>
  </header>

  <main id="top" class="mx-auto max-w-6xl px-4 sm:px-6 pb-20">
    <!-- Compact Hero Header -->
    <section class="pt-8 pb-6 sm:pt-10 sm:pb-7">
      <div
        class="flex flex-col gap-5 lg:flex-row lg:items-end lg:justify-between"
      >
        <div class="max-w-2xl space-y-2.5">
          <div
            class="inline-flex items-center gap-2 rounded-full border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-3 py-1 text-[11px] font-semibold text-[var(--site-text-secondary)]"
          >
            <span class="h-1.5 w-1.5 rounded-full bg-emerald-500"></span>
            <span>{t("hero.badge")}</span>
          </div>
          <h1
            class="text-2xl sm:text-4xl font-bold tracking-tight leading-tight"
          >
            {t("hero.title")}
          </h1>
          <p
            class="text-sm sm:text-[15px] leading-relaxed text-[var(--site-text-secondary)]"
          >
            {t("hero.subtitle")}
          </p>
        </div>

        <div class="flex flex-wrap items-center gap-2.5 shrink-0">
          <button
            type="button"
            class="site-btn site-btn-primary h-10 px-4"
            onclick={focusTryStage}
          >
            <span>{t("hero.ctaTry")}</span>
            <kbd
              class="rounded border border-current/25 px-1.5 py-0.5 font-mono text-[11px]"
            >
              ;
            </kbd>
          </button>
          <a href="#install" class="site-btn h-10 px-4">
            {t("hero.ctaDownload")}
          </a>
        </div>
      </div>
    </section>

    <!-- Primary Interactive Experience Stage -->
    <section
      id="experience"
      bind:this={stageSectionEl}
      class="scroll-mt-16 space-y-4"
    >
      <!-- Mode Switcher & Toolbar -->
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div
          class="inline-flex rounded-xl border border-[var(--site-border)] bg-[var(--site-bg-elevated)] p-1"
          role="tablist"
        >
          <button
            type="button"
            role="tab"
            aria-selected={stageMode === "sandbox"}
            class="rounded-lg px-3.5 py-1.5 text-xs sm:text-sm font-semibold transition {stageMode ===
            'sandbox'
              ? 'site-pill-active shadow-sm'
              : 'text-[var(--site-text-secondary)] hover:text-[var(--site-text)]'}"
            onclick={() => {
              stageMode = "sandbox";
            }}
          >
            {t("stage.mode.sandbox")}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={stageMode === "playground"}
            class="rounded-lg px-3.5 py-1.5 text-xs sm:text-sm font-semibold transition {stageMode ===
            'playground'
              ? 'site-pill-active shadow-sm'
              : 'text-[var(--site-text-secondary)] hover:text-[var(--site-text)]'}"
            onclick={() => {
              stageMode = "playground";
            }}
          >
            {t("stage.mode.playground")}
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          {#if stageMode === "sandbox"}
            <button
              type="button"
              class="site-btn h-9 px-3 text-xs {demoRunning
                ? 'border-indigo-500/60 text-indigo-500 dark:text-indigo-300'
                : ''}"
              onclick={() => sandboxRef?.startAutoDemo()}
            >
              <span>{demoRunning ? "■" : "▶"}</span>
              <span>
                {demoRunning ? t("stage.stopDemo") : t("stage.autoDemo")}
              </span>
            </button>
          {/if}
          <button
            type="button"
            class="site-btn h-9 px-3 text-xs {showConfig
              ? 'border-[var(--site-accent)]'
              : ''}"
            onclick={() => {
              showConfig = !showConfig;
            }}
          >
            <span>⚙</span>
            <span>{t("stage.customize")}</span>
          </button>
        </div>
      </div>

      <!-- Optional Live Config Panel -->
      {#if showConfig}
        <ConfigDrawer
          {locale}
          {config}
          {preset}
          {palette}
          onSelectPreset={handleSelectPreset}
          onSelectPalette={handleSelectPalette}
          onChangeAlpha={handleChangeAlpha}
          onToggleGrid={handleToggleGrid}
          onToggleDiagonals={handleToggleDiagonals}
          onToggleSmoothMove={handleToggleSmoothMove}
          onReset={handleResetConfig}
        />
      {/if}

      <!-- Active Interactive Stage -->
      <div class="site-card rounded-2xl p-3.5 sm:p-5">
        {#if stageMode === "sandbox"}
          <DesktopSandbox
            bind:this={sandboxRef}
            {locale}
            {config}
            isActive={stageMode === "sandbox"}
            onDemoStateChange={(running) => {
              demoRunning = running;
            }}
          />
        {:else}
          <BubblePlayground {locale} {config} />
        {/if}
      </div>

      <!-- Compact Shortcut Reference Strip -->
      <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6 text-xs">
        {#each [{ keys: [";", "Ctrl+;"], label: t("shortcuts.activate") }, { keys: ["Enter"], label: t("shortcuts.action") }, { keys: ["Space"], label: t("shortcuts.direct") }, { keys: ["← ↑ ↓ →"], label: t("shortcuts.nudge") }, { keys: ["Backspace"], label: t("shortcuts.undo") }, { keys: ["Esc"], label: t("shortcuts.cancel") }] as item, idx (idx)}
          <div
            class="site-card-flat flex items-center justify-between gap-2 rounded-xl px-3 py-2"
          >
            <span class="text-[var(--site-text-muted)] truncate"
              >{item.label}</span
            >
            <div class="flex items-center gap-1 shrink-0">
              <kbd class="site-kbd">{item.keys[0]}</kbd>
            </div>
          </div>
        {/each}
      </div>
    </section>

    <!-- Concise 3-Column Highlights -->
    <section class="mt-14 space-y-5">
      <h2 class="text-lg sm:text-xl font-bold tracking-tight">
        {t("features.title")}
      </h2>
      <div class="grid gap-4 md:grid-cols-3">
        {#each [{ num: "01", title: t("features.f1.title"), desc: t("features.f1.desc") }, { num: "02", title: t("features.f2.title"), desc: t("features.f2.desc") }, { num: "03", title: t("features.f3.title"), desc: t("features.f3.desc") }] as feat (feat.num)}
          <div class="site-card-flat rounded-2xl p-5 space-y-2">
            <div
              class="font-mono text-xs font-semibold text-[var(--site-text-muted)]"
            >
              {feat.num}
            </div>
            <h3 class="text-sm font-bold">{feat.title}</h3>
            <p
              class="text-xs leading-relaxed text-[var(--site-text-secondary)]"
            >
              {feat.desc}
            </p>
          </div>
        {/each}
      </div>
    </section>

    <!-- Desktop Install Section -->
    <section id="install" class="mt-14 scroll-mt-20 space-y-5">
      <div class="flex flex-wrap items-end justify-between gap-3">
        <div class="space-y-1">
          <h2 class="text-lg sm:text-xl font-bold tracking-tight">
            {t("install.title")}
          </h2>
          <p class="text-xs sm:text-sm text-[var(--site-text-secondary)]">
            {t("install.subtitle")}
          </p>
        </div>
        <a
          href="https://github.com/xhugoliu/clickey/releases"
          target="_blank"
          rel="noreferrer"
          class="site-btn site-btn-primary h-9 px-4 text-xs"
        >
          {t("install.openReleases")} ↗
        </a>
      </div>

      <div class="grid gap-4 lg:grid-cols-3">
        <!-- macOS -->
        <div
          class="site-card-flat rounded-2xl p-5 flex flex-col justify-between gap-3"
        >
          <div class="space-y-1.5">
            <h3 class="text-sm font-bold">{t("install.mac.title")}</h3>
            <p class="text-xs text-[var(--site-text-secondary)]">
              {t("install.mac.desc")}
            </p>
          </div>
          <div class="space-y-2">
            <pre
              class="overflow-x-auto rounded-lg border border-[var(--site-border)] bg-[var(--site-bg-subtle)] p-2.5 font-mono text-[11px] leading-relaxed text-[var(--site-text)]">{brewCommand}</pre>
            <button
              type="button"
              class="site-btn h-8 w-full text-xs"
              onclick={copyBrewCommand}
            >
              {copiedBrew ? t("install.copied") : t("install.copy")}
            </button>
          </div>
        </div>

        <!-- Windows -->
        <div
          class="site-card-flat rounded-2xl p-5 flex flex-col justify-between gap-3"
        >
          <div class="space-y-1.5">
            <h3 class="text-sm font-bold">{t("install.win.title")}</h3>
            <p
              class="text-xs leading-relaxed text-[var(--site-text-secondary)]"
            >
              {t("install.win.desc")}
            </p>
          </div>
          <a
            href="https://github.com/xhugoliu/clickey/releases/latest"
            target="_blank"
            rel="noreferrer"
            class="site-btn h-8 w-full text-xs"
          >
            Clickey_*_x64_en-US.msi ↗
          </a>
        </div>

        <!-- Linux -->
        <div
          class="site-card-flat rounded-2xl p-5 flex flex-col justify-between gap-3"
        >
          <div class="space-y-1.5">
            <h3 class="text-sm font-bold">{t("install.linux.title")}</h3>
            <p
              class="text-xs leading-relaxed text-[var(--site-text-secondary)]"
            >
              {t("install.linux.desc")}
            </p>
          </div>
          <a
            href="https://github.com/xhugoliu/clickey/releases/latest"
            target="_blank"
            rel="noreferrer"
            class="site-btn h-8 w-full text-xs"
          >
            Clickey_*_linux_x64.tar.gz ↗
          </a>
        </div>
      </div>
    </section>
  </main>

  <footer class="border-t border-[var(--site-border)] py-6">
    <div
      class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-3 px-4 sm:px-6 text-xs text-[var(--site-text-muted)]"
    >
      <span>{t("footer.note")}</span>
      <div class="flex items-center gap-4">
        <a
          href="https://github.com/xhugoliu/clickey"
          target="_blank"
          rel="noreferrer"
          class="hover:text-[var(--site-text)]"
        >
          GitHub
        </a>
        <a
          href="https://github.com/xhugoliu/clickey/releases"
          target="_blank"
          rel="noreferrer"
          class="hover:text-[var(--site-text)]"
        >
          Releases
        </a>
      </div>
    </div>
  </footer>
</div>
