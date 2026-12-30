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

  let locale = $state<SiteLocale>(detectInitialLocale());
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
      setTimeout(() => sandboxRef?.activateOverlay(), 220);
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
  });
</script>

<div class="site-shell">
  <div class="mx-auto max-w-[1120px] px-5 sm:px-10">
    <!-- CrAnE-inspired minimal masthead -->
    <header
      class="flex items-center justify-between gap-6 border-b border-[var(--line)] py-6"
    >
      <a href="#top" class="flex items-baseline gap-4 no-underline">
        <span class="flex items-center gap-2.5 self-center">
          <svg
            width="22"
            height="22"
            viewBox="0 0 512 512"
            fill="none"
            aria-hidden="true"
            class="rounded-[4px] border border-[#d6d6d6]"
          >
            <rect
              x="16"
              y="16"
              width="480"
              height="480"
              rx="92"
              fill="#EDEDED"
            />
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
          <span
            class="text-[22px] font-normal tracking-[-0.045em] leading-none text-[#3c3c3c]"
          >
            Clickey
          </span>
        </span>
        <span
          class="hidden sm:inline font-mono text-[10px] tracking-[0.1em] text-[var(--ink-quiet)]"
        >
          LAYERED GRID POINTER
        </span>
      </a>

      <nav class="flex items-center gap-5">
        <a href="#install" class="site-link hidden sm:inline">
          {t("nav.install")}
        </a>
        <button
          type="button"
          class="site-link cursor-pointer border-0 bg-transparent p-0"
          onclick={toggleLocale}
        >
          {locale === "zh-CN" ? "EN" : "中文"}
        </button>
        <a
          href="https://github.com/xhugoliu/clickey"
          target="_blank"
          rel="noreferrer"
          class="site-link"
        >
          {t("nav.github")} ↗
        </a>
      </nav>
    </header>

    <main id="top" class="pb-16">
      <!-- Quiet Editorial Intro -->
      <section class="pt-7 pb-6">
        <div
          class="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between"
        >
          <div class="max-w-2xl space-y-2">
            <h1
              class="text-xl sm:text-[28px] font-normal tracking-[-0.025em] leading-snug text-[#262626]"
            >
              {t("hero.title")}
            </h1>
            <p class="text-[13px] leading-relaxed text-[var(--ink-secondary)]">
              {t("hero.subtitle")}
            </p>
          </div>

          <div class="flex flex-wrap items-center gap-2 shrink-0">
            <button
              type="button"
              class="site-btn site-btn-primary h-8 px-3.5"
              onclick={focusTryStage}
            >
              <span>{t("hero.ctaTry")}</span>
              <kbd
                class="rounded-[2px] border border-current/25 px-1 font-mono text-[10px] opacity-80"
              >
                ;
              </kbd>
            </button>
            <a href="#install" class="site-btn h-8 px-3.5">
              {t("hero.ctaDownload")}
            </a>
          </div>
        </div>
      </section>

      <!-- Primary Interactive Stage -->
      <section
        id="experience"
        bind:this={stageSectionEl}
        class="scroll-mt-6 space-y-4"
      >
        <!-- Hairline Mode Tabs & Quiet Controls -->
        <div
          class="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--line)]"
        >
          <div class="flex items-center gap-6" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={stageMode === "sandbox"}
              class="site-tab"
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
              class="site-tab"
              onclick={() => {
                stageMode = "playground";
              }}
            >
              {t("stage.mode.playground")}
            </button>
          </div>

          <div class="flex items-center gap-4 pb-1.5">
            {#if stageMode === "sandbox"}
              <button
                type="button"
                class="site-link inline-flex items-center gap-1.5 border-0 bg-transparent p-0 {demoRunning
                  ? '!text-[#222222]'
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
              class="site-link inline-flex items-center gap-1.5 border-0 bg-transparent p-0 {showConfig
                ? '!text-[#222222]'
                : ''}"
              onclick={() => {
                showConfig = !showConfig;
              }}
            >
              <span>{showConfig ? "−" : "+"}</span>
              <span>{t("stage.customize")}</span>
            </button>
          </div>
        </div>

        <!-- Optional Live Config Drawer -->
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

        <!-- Active Stage Frame -->
        <div class="site-frame rounded-[6px] p-3.5 sm:p-4">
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

        <!-- Compact Hairline Shortcut Strip -->
        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
          {#each [{ key: ";", label: t("shortcuts.activate") }, { key: "Enter", label: t("shortcuts.action") }, { key: "Space", label: t("shortcuts.direct") }, { key: "←↑↓→", label: t("shortcuts.nudge") }, { key: "⌫", label: t("shortcuts.undo") }, { key: "Esc", label: t("shortcuts.cancel") }] as item, idx (idx)}
            <div
              class="site-frame-soft flex items-center justify-between gap-2 rounded-[4px] px-2.5 py-1.5 text-[11px]"
            >
              <span class="truncate text-[var(--ink-quiet)]">{item.label}</span>
              <kbd class="site-kbd shrink-0">{item.key}</kbd>
            </div>
          {/each}
        </div>
      </section>

      <!-- Architectural 3-Column Overview -->
      <section class="mt-14 border-t border-[var(--line)] pt-8">
        <div class="grid gap-8 md:grid-cols-3">
          {#each [{ num: "01", title: t("features.f1.title"), desc: t("features.f1.desc") }, { num: "02", title: t("features.f2.title"), desc: t("features.f2.desc") }, { num: "03", title: t("features.f3.title"), desc: t("features.f3.desc") }] as feat (feat.num)}
            <div class="space-y-1.5">
              <div
                class="font-mono text-[10px] tracking-[0.12em] text-[var(--ink-quiet)]"
              >
                {feat.num}
              </div>
              <h3 class="text-[13px] font-medium text-[var(--ink)]">
                {feat.title}
              </h3>
              <p
                class="text-[12px] leading-relaxed text-[var(--ink-secondary)]"
              >
                {feat.desc}
              </p>
            </div>
          {/each}
        </div>
      </section>

      <!-- Desktop Install Section -->
      <section
        id="install"
        class="mt-12 scroll-mt-8 border-t border-[var(--line)] pt-8 space-y-5"
      >
        <div class="flex flex-wrap items-end justify-between gap-3">
          <div class="space-y-1">
            <h2 class="text-base font-medium tracking-tight text-[var(--ink)]">
              {t("install.title")}
            </h2>
            <p class="text-xs text-[var(--ink-secondary)]">
              {t("install.subtitle")}
            </p>
          </div>
          <a
            href="https://github.com/xhugoliu/clickey/releases"
            target="_blank"
            rel="noreferrer"
            class="site-link"
          >
            {t("install.openReleases")} ↗
          </a>
        </div>

        <div class="grid gap-4 lg:grid-cols-3">
          <!-- macOS -->
          <div
            class="site-frame-soft flex flex-col justify-between gap-3 rounded-[4px] p-4"
          >
            <div class="space-y-1">
              <h3 class="text-xs font-medium text-[var(--ink)]">
                {t("install.mac.title")}
              </h3>
              <p
                class="text-[11px] leading-relaxed text-[var(--ink-secondary)]"
              >
                {t("install.mac.desc")}
              </p>
            </div>
            <div class="space-y-2">
              <pre
                class="overflow-x-auto rounded-[3px] border border-[var(--line)] bg-[var(--surface-card)] p-2.5 font-mono text-[10.5px] leading-relaxed text-[var(--ink)]">{brewCommand}</pre>
              <button
                type="button"
                class="site-btn h-7 w-full text-[11px]"
                onclick={copyBrewCommand}
              >
                {copiedBrew ? t("install.copied") : t("install.copy")}
              </button>
            </div>
          </div>

          <!-- Windows -->
          <div
            class="site-frame-soft flex flex-col justify-between gap-3 rounded-[4px] p-4"
          >
            <div class="space-y-1">
              <h3 class="text-xs font-medium text-[var(--ink)]">
                {t("install.win.title")}
              </h3>
              <p
                class="text-[11px] leading-relaxed text-[var(--ink-secondary)]"
              >
                {t("install.win.desc")}
              </p>
            </div>
            <a
              href="https://github.com/xhugoliu/clickey/releases/latest"
              target="_blank"
              rel="noreferrer"
              class="site-btn h-7 w-full font-mono text-[11px]"
            >
              Clickey_*_x64_en-US.msi ↗
            </a>
          </div>

          <!-- Linux -->
          <div
            class="site-frame-soft flex flex-col justify-between gap-3 rounded-[4px] p-4"
          >
            <div class="space-y-1">
              <h3 class="text-xs font-medium text-[var(--ink)]">
                {t("install.linux.title")}
              </h3>
              <p
                class="text-[11px] leading-relaxed text-[var(--ink-secondary)]"
              >
                {t("install.linux.desc")}
              </p>
            </div>
            <a
              href="https://github.com/xhugoliu/clickey/releases/latest"
              target="_blank"
              rel="noreferrer"
              class="site-btn h-7 w-full font-mono text-[11px]"
            >
              Clickey_*_linux_x64.tar.gz ↗
            </a>
          </div>
        </div>
      </section>
    </main>

    <footer
      class="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--line)] py-6 font-mono text-[11px] text-[var(--ink-quiet)]"
    >
      <span>{t("footer.note")}</span>
      <div class="flex items-center gap-5">
        <a
          href="https://github.com/xhugoliu/clickey"
          target="_blank"
          rel="noreferrer"
          class="site-link"
        >
          GitHub
        </a>
        <a
          href="https://github.com/xhugoliu/clickey/releases"
          target="_blank"
          rel="noreferrer"
          class="site-link"
        >
          Releases
        </a>
      </div>
    </footer>
  </div>
</div>
