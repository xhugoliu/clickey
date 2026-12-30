<script lang="ts">
  import { untrack } from "svelte";
  import {
    applyKey,
    createInitialState,
    getCurrentStep,
    normalizeKeyCode,
  } from "$lib/core";
  import type {
    AppConfig,
    MouseAction,
    Point,
    Region,
    RuntimeState,
  } from "$lib/core";
  import OverlayCanvas from "./OverlayCanvas.svelte";
  import {
    interpolateRegion,
    resolveKeysForPoint,
    sampleCurvedPath,
  } from "../lib/pointer-sim";
  import { translate, type SiteLocale, type SiteMessageKey } from "../lib/i18n";

  const SANDBOX_REGION: Region = { x: 0, y: 0, width: 1200, height: 675 };
  const ACTION_ORDER: MouseAction[] = [
    "left",
    "right",
    "middle",
    "moveOnly",
    "drag",
  ];

  type FilterTab = "all" | "todo" | "done";
  type ClickRipple = {
    id: number;
    x: number;
    y: number;
    action: MouseAction;
  };
  type TaskItem = {
    id: string;
    labelKey: SiteMessageKey;
    done: boolean;
  };

  let {
    locale,
    config,
    isActive = true,
    onDemoStateChange,
  } = $props<{
    locale: SiteLocale;
    config: AppConfig;
    isActive?: boolean;
    onDemoStateChange?: (running: boolean) => void;
  }>();

  const t = (key: SiteMessageKey, params?: Record<string, string | number>) =>
    translate(locale, key, params);

  let boardEl: HTMLDivElement | null = null;
  let runtime = $state<RuntimeState | null>(null);
  let displayRegion = $state<Region | null>(null);
  let activeAction = $state<MouseAction>("left");
  let dragStartPoint = $state<Point | null>(null);
  let actionHintText = $state("");
  let actionHintOpacity = $state(0);
  let keyTrail = $state<string[]>([]);
  let usedNudgeInSession = $state(false);
  let isDemoRunning = $state(false);

  // Virtual pointer state
  let pointerPos = $state<Point>({ x: 165, y: 560 });
  let pointerGrabbing = $state(false);
  let pointerVisible = $state(true);
  let draggingGhostPos = $state<Point | null>(null);
  let ripples = $state<ClickRipple[]>([]);
  let rippleSeed = 0;

  // Interactive simulated desktop state
  let activeFilter = $state<FilterTab>("all");
  let tasks = $state<TaskItem[]>([
    { id: "task-1", labelKey: "sandbox.app.task1", done: false },
    { id: "task-2", labelKey: "sandbox.app.task2", done: false },
    { id: "task-3", labelKey: "sandbox.app.task3", done: false },
  ]);
  let cardLocation = $state<"todo" | "done">("todo");
  let isStarred = $state(false);
  let clickCounter = $state(0);
  let filePinned = $state(false);
  let fileReviewed = $state(false);
  let contextMenuPos = $state<Point | null>(null);
  let lastEventText = $state("");

  // Micro-missions
  let missionLeftClick = $state(false);
  let missionRightClick = $state(false);
  let missionDrag = $state(false);
  let missionNudge = $state(false);

  let actionHintTimer: ReturnType<typeof setTimeout> | null = null;
  let regionAnimFrame: number | null = null;
  let pointerAnimFrame: number | null = null;
  let demoAbort = { cancelled: false };

  const currentStep = $derived(
    runtime ? getCurrentStep(config, runtime) : null,
  );
  const filteredTasks = $derived(
    tasks.filter((task) => {
      if (activeFilter === "todo") return !task.done;
      if (activeFilter === "done") return task.done;
      return true;
    }),
  );

  function actionLabel(action: MouseAction, dragStart: Point | null): string {
    switch (action) {
      case "left":
        return t("action.left");
      case "right":
        return t("action.right");
      case "middle":
        return t("action.middle");
      case "moveOnly":
        return t("action.moveOnly");
      case "drag":
        return dragStart ? t("action.dragEnd") : t("action.dragStart");
      default:
        return t("action.left");
    }
  }

  function formatKeyBadge(key: string): string {
    if (key === " ") return "Space";
    if (key === "Escape" || key === "Esc") return "Esc";
    if (key === "Backspace") return "⌫";
    if (key === "Enter") return "Enter";
    if (key === "ArrowLeft") return "←";
    if (key === "ArrowRight") return "→";
    if (key === "ArrowUp") return "↑";
    if (key === "ArrowDown") return "↓";
    return key.length === 1 ? key.toUpperCase() : key;
  }

  function pushKey(label: string) {
    keyTrail = [...keyTrail.slice(-7), label];
  }

  function clearActionHintTimer() {
    if (actionHintTimer) {
      clearTimeout(actionHintTimer);
      actionHintTimer = null;
    }
  }

  function flashActionHint(label: string, durationMs = 1050) {
    clearActionHintTimer();
    actionHintText = label;
    actionHintOpacity = 1;
    actionHintTimer = setTimeout(() => {
      actionHintOpacity = 0;
      actionHintTimer = null;
    }, durationMs);
  }

  function animateRegionTo(target: Region) {
    if (regionAnimFrame !== null) {
      cancelAnimationFrame(regionAnimFrame);
      regionAnimFrame = null;
    }
    const start = displayRegion ?? target;
    const startTime = performance.now();
    const duration = 115;

    const tick = (now: number) => {
      const progress = Math.min(1, (now - startTime) / duration);
      displayRegion = interpolateRegion(start, target, progress);
      if (progress < 1) {
        regionAnimFrame = requestAnimationFrame(tick);
      } else {
        displayRegion = { ...target };
        regionAnimFrame = null;
      }
    };

    regionAnimFrame = requestAnimationFrame(tick);
  }

  function spawnRipple(point: Point, action: MouseAction) {
    const id = ++rippleSeed;
    ripples = [...ripples, { id, x: point.x, y: point.y, action }];
    setTimeout(() => {
      ripples = ripples.filter((item) => item.id !== id);
    }, 520);
  }

  function cancelPointerAnim() {
    if (pointerAnimFrame !== null) {
      cancelAnimationFrame(pointerAnimFrame);
      pointerAnimFrame = null;
    }
  }

  function animatePointerMove(
    from: Point,
    to: Point,
    durationMs: number,
    onFrame?: (pos: Point) => void,
  ): Promise<void> {
    cancelPointerAnim();
    if (!config.mouse.smoothMove || durationMs <= 0) {
      pointerPos = { ...to };
      onFrame?.(pointerPos);
      return Promise.resolve();
    }

    return new Promise((resolve) => {
      const startTime = performance.now();
      const tick = (now: number) => {
        const progress = Math.min(1, (now - startTime) / durationMs);
        const pos = sampleCurvedPath(from, to, progress);
        pointerPos = pos;
        onFrame?.(pos);
        if (progress < 1) {
          pointerAnimFrame = requestAnimationFrame(tick);
        } else {
          pointerAnimFrame = null;
          resolve();
        }
      };
      pointerAnimFrame = requestAnimationFrame(tick);
    });
  }

  function findTargetIdAt(point: Point): string | null {
    if (!boardEl) {
      return null;
    }
    const rect = boardEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return null;
    }
    const clientX = rect.left + (point.x / SANDBOX_REGION.width) * rect.width;
    const clientY = rect.top + (point.y / SANDBOX_REGION.height) * rect.height;
    const hits = document.elementsFromPoint(clientX, clientY);
    for (const el of hits) {
      const target = el.closest("[data-sandbox-target]");
      if (target && boardEl.contains(target)) {
        return target.getAttribute("data-sandbox-target");
      }
    }
    return null;
  }

  function getElementVirtualCenter(targetId: string): Point | null {
    if (!boardEl) {
      return null;
    }
    const boardRect = boardEl.getBoundingClientRect();
    const targetEl = boardEl.querySelector(
      `[data-sandbox-target="${targetId}"]`,
    );
    if (!targetEl || boardRect.width <= 0 || boardRect.height <= 0) {
      return null;
    }
    const elRect = targetEl.getBoundingClientRect();
    const centerX = elRect.left + elRect.width / 2;
    const centerY = elRect.top + elRect.height / 2;
    return {
      x: Math.round(
        ((centerX - boardRect.left) / boardRect.width) * SANDBOX_REGION.width,
      ),
      y: Math.round(
        ((centerY - boardRect.top) / boardRect.height) * SANDBOX_REGION.height,
      ),
    };
  }

  function applySimulatedClick(point: Point, action: MouseAction) {
    const targetId = findTargetIdAt(point);

    if (action === "moveOnly") {
      lastEventText = t("sandbox.app.eventMove", { x: point.x, y: point.y });
      return;
    }

    if (action === "right") {
      lastEventText = t("sandbox.app.eventRight", { x: point.x, y: point.y });
      if (targetId === "context-card" || targetId === "drag-card") {
        contextMenuPos = {
          x: Math.min(point.x, SANDBOX_REGION.width - 210),
          y: Math.min(point.y, SANDBOX_REGION.height - 155),
        };
        missionRightClick = true;
      } else {
        contextMenuPos = {
          x: Math.min(point.x, SANDBOX_REGION.width - 210),
          y: Math.min(point.y, SANDBOX_REGION.height - 155),
        };
        missionRightClick = true;
      }
      return;
    }

    if (action === "middle") {
      lastEventText = t("sandbox.app.eventMiddle", { x: point.x, y: point.y });
      clickCounter += 1;
      return;
    }

    // Left click
    lastEventText = t("sandbox.app.eventLeft", { x: point.x, y: point.y });

    if (targetId === "menu-pin") {
      filePinned = !filePinned;
      contextMenuPos = null;
      return;
    }
    if (targetId === "menu-mark") {
      fileReviewed = !fileReviewed;
      contextMenuPos = null;
      return;
    }
    if (targetId === "menu-close") {
      contextMenuPos = null;
      return;
    }

    // Clicking outside context menu dismisses it
    if (contextMenuPos) {
      contextMenuPos = null;
    }

    if (targetId?.startsWith("task-")) {
      tasks = tasks.map((item) =>
        item.id === targetId ? { ...item, done: !item.done } : item,
      );
      missionLeftClick = true;
      return;
    }
    if (targetId === "filter-all") {
      activeFilter = "all";
      return;
    }
    if (targetId === "filter-todo") {
      activeFilter = "todo";
      return;
    }
    if (targetId === "filter-done") {
      activeFilter = "done";
      return;
    }
    if (targetId === "btn-star") {
      isStarred = !isStarred;
      missionLeftClick = true;
      return;
    }
    if (targetId === "btn-inc") {
      clickCounter += 1;
      missionLeftClick = true;
      return;
    }
    if (targetId === "btn-dec") {
      clickCounter = Math.max(0, clickCounter - 1);
      return;
    }
    if (targetId === "context-card") {
      clickCounter += 1;
      return;
    }
  }

  async function executeAction(
    point: Point,
    action: MouseAction,
    dragStart: Point | null,
    wasDirectSpace: boolean,
  ) {
    if (usedNudgeInSession && wasDirectSpace) {
      missionNudge = true;
    }

    if (action === "drag" && dragStart) {
      const startTarget = findTargetIdAt(dragStart);
      const pickedCard = startTarget === "drag-card";

      await animatePointerMove(pointerPos, dragStart, 240);
      pointerGrabbing = true;
      spawnRipple(dragStart, "left");
      if (pickedCard) {
        draggingGhostPos = { ...dragStart };
      }

      await animatePointerMove(dragStart, point, 360, (pos) => {
        if (pickedCard) {
          draggingGhostPos = { ...pos };
        }
      });

      pointerGrabbing = false;
      draggingGhostPos = null;
      spawnRipple(point, "drag");

      const endTarget = findTargetIdAt(point);
      if (pickedCard) {
        if (endTarget === "drop-done" || point.x > 640) {
          cardLocation = "done";
          missionDrag = true;
        } else if (endTarget === "drop-todo" || point.x <= 640) {
          cardLocation = "todo";
        }
      }
      lastEventText = t("sandbox.app.eventDrag", {
        x1: dragStart.x,
        y1: dragStart.y,
        x2: point.x,
        y2: point.y,
      });
      return;
    }

    await animatePointerMove(pointerPos, point, 260);
    if (action !== "moveOnly") {
      spawnRipple(point, action);
    }
    applySimulatedClick(point, action);
  }

  export function activateOverlay(fromAutoDemo = false) {
    if (!fromAutoDemo && isDemoRunning) {
      stopAutoDemo();
    }
    if (runtime) {
      closeOverlay();
      return;
    }
    activeAction = "left";
    dragStartPoint = null;
    usedNudgeInSession = false;
    keyTrail = [";"];
    const initial = createInitialState(config, SANDBOX_REGION);
    runtime = initial;
    displayRegion = { ...SANDBOX_REGION };
    flashActionHint(actionLabel(activeAction, null), 1050);
  }

  export function closeOverlay() {
    clearActionHintTimer();
    actionHintOpacity = 0;
    runtime = null;
    displayRegion = null;
    dragStartPoint = null;
    usedNudgeInSession = false;
  }

  export function resetDesktop() {
    stopAutoDemo();
    closeOverlay();
    activeFilter = "all";
    tasks = [
      { id: "task-1", labelKey: "sandbox.app.task1", done: false },
      { id: "task-2", labelKey: "sandbox.app.task2", done: false },
      { id: "task-3", labelKey: "sandbox.app.task3", done: false },
    ];
    cardLocation = "todo";
    isStarred = false;
    clickCounter = 0;
    filePinned = false;
    fileReviewed = false;
    contextMenuPos = null;
    keyTrail = [];
    lastEventText = "";
    pointerPos = { x: 165, y: 560 };
    pointerGrabbing = false;
    draggingGhostPos = null;
    missionLeftClick = false;
    missionRightClick = false;
    missionDrag = false;
    missionNudge = false;
  }

  function processOverlayKey(key: string) {
    if (!runtime) {
      return;
    }

    const normalized = normalizeKeyCode(key);

    // Cycle action with Enter
    if (normalized === normalizeKeyCode(config.hotkeys.controls.switchAction)) {
      const idx = ACTION_ORDER.indexOf(activeAction);
      activeAction = ACTION_ORDER[(idx + 1) % ACTION_ORDER.length] ?? "left";
      if (activeAction !== "drag") {
        dragStartPoint = null;
      }
      pushKey("Enter");
      flashActionHint(actionLabel(activeAction, dragStartPoint), 1150);
      return;
    }

    // Return from drag phase 2 to drag phase 1 when history is empty
    if (
      activeAction === "drag" &&
      dragStartPoint &&
      runtime.history.length === 0 &&
      normalized === normalizeKeyCode(config.hotkeys.controls.undo)
    ) {
      dragStartPoint = null;
      pushKey("⌫");
      flashActionHint(actionLabel("drag", null), 1150);
      return;
    }

    if (
      normalized === "left" ||
      normalized === "right" ||
      normalized === "up" ||
      normalized === "down"
    ) {
      usedNudgeInSession = true;
    }

    const wasDirectSpace =
      normalized === normalizeKeyCode(config.hotkeys.controls.directClick);

    const result = applyKey(config, runtime, key);
    if (!result.didAdvance) {
      return;
    }

    pushKey(formatKeyBadge(key));

    if (result.clickPoint) {
      if (activeAction === "drag" && !dragStartPoint) {
        dragStartPoint = result.clickPoint;
        const nextState = createInitialState(config, SANDBOX_REGION);
        runtime = nextState;
        animateRegionTo(nextState.region);
        flashActionHint(actionLabel("drag", dragStartPoint), 1300);
        return;
      }

      const finalAction = activeAction;
      const finalDragStart = dragStartPoint;
      const finalPoint = result.clickPoint;
      closeOverlay();
      void executeAction(
        finalPoint,
        finalAction,
        finalDragStart,
        wasDirectSpace,
      );
      return;
    }

    if (result.state.done) {
      closeOverlay();
      return;
    }

    runtime = result.state;
    animateRegionTo(result.state.region);
  }

  function isEditableElement(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) {
      return false;
    }
    const tag = target.tagName;
    return (
      tag === "INPUT" ||
      tag === "TEXTAREA" ||
      tag === "SELECT" ||
      target.isContentEditable
    );
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (!isActive || isEditableElement(event.target)) {
      return;
    }

    const isActivationCombo =
      (event.key === ";" || event.code === "Semicolon") &&
      (event.ctrlKey || event.metaKey || event.altKey || !runtime);

    if (isActivationCombo) {
      event.preventDefault();
      if (isDemoRunning) {
        stopAutoDemo();
      }
      activateOverlay();
      return;
    }

    if (isDemoRunning && !event.metaKey && !event.ctrlKey && !event.altKey) {
      stopAutoDemo();
    }

    if (!runtime) {
      return;
    }

    if (event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    processOverlayKey(event.key);
  }

  function sleep(ms: number, token: { cancelled: boolean }): Promise<boolean> {
    return new Promise((resolve) => {
      setTimeout(() => resolve(!token.cancelled), ms);
    });
  }

  export function stopAutoDemo() {
    demoAbort.cancelled = true;
    if (isDemoRunning) {
      isDemoRunning = false;
      onDemoStateChange?.(false);
    }
  }

  export async function startAutoDemo() {
    if (isDemoRunning) {
      stopAutoDemo();
      return;
    }
    resetDesktop();
    const token = { cancelled: false };
    demoAbort = token;
    isDemoRunning = true;
    onDemoStateChange?.(true);

    // Wait a tick so DOM resets cleanly
    if (!(await sleep(180, token))) return;

    while (!token.cancelled) {
      // Beat 1: Left-click Task 1 using full layered keys
      const task1Center = getElementVirtualCenter("task-1") ?? {
        x: 245,
        y: 256,
      };
      const task1Plan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        task1Center,
      );

      activateOverlay(true);
      if (!(await sleep(750, token))) break;

      for (const k of task1Plan.keys) {
        processOverlayKey(k);
        if (!(await sleep(620, token))) break;
      }
      if (token.cancelled) break;
      if (!(await sleep(950, token))) break;

      // Beat 2: Right-click release-notes card to pop context menu
      const ctxCenter = getElementVirtualCenter("context-card") ?? {
        x: 280,
        y: 515,
      };
      const ctxPlan = resolveKeysForPoint(config, SANDBOX_REGION, ctxCenter, 2);

      activateOverlay(true);
      if (!(await sleep(520, token))) break;
      processOverlayKey("Enter"); // Left -> Right
      if (!(await sleep(680, token))) break;

      for (const k of ctxPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(560, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(1050, token))) break;

      // Beat 3: Two-phase Drag card from In Progress to Done
      const cardCenter = getElementVirtualCenter("drag-card") ?? {
        x: 685,
        y: 286,
      };
      const doneCenter = getElementVirtualCenter("drop-done") ?? {
        x: 965,
        y: 330,
      };
      const startPlan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        cardCenter,
        2,
      );
      const endPlan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        doneCenter,
        2,
      );

      activateOverlay(true);
      if (!(await sleep(450, token))) break;
      for (let i = 0; i < 4; i += 1) {
        processOverlayKey("Enter"); // -> Drag
        if (!(await sleep(170, token))) break;
      }
      if (token.cancelled) break;
      if (!(await sleep(620, token))) break;

      for (const k of startPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(500, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(760, token))) break;

      for (const k of endPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(500, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(1650, token))) break;

      // Clean reset between loops
      activeFilter = "all";
      tasks = tasks.map((item) => ({ ...item, done: false }));
      cardLocation = "todo";
      contextMenuPos = null;
      if (!(await sleep(550, token))) break;
    }

    if (demoAbort === token) {
      isDemoRunning = false;
      onDemoStateChange?.(false);
    }
  }

  $effect(() => {
    void config;
    untrack(() => {
      if (runtime) {
        closeOverlay();
      }
    });
  });

  $effect(() => {
    if (!isActive) {
      untrack(() => {
        stopAutoDemo();
        closeOverlay();
      });
    }
  });

  $effect(() => {
    return () => {
      stopAutoDemo();
      clearActionHintTimer();
      cancelPointerAnim();
      if (regionAnimFrame !== null) {
        cancelAnimationFrame(regionAnimFrame);
      }
    };
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div class="space-y-3">
  <!-- Status & Guided Missions Bar -->
  <div class="flex flex-wrap items-center justify-between gap-2.5 text-xs">
    <div class="flex flex-wrap items-center gap-1.5">
      <span class="font-medium text-[var(--site-text-muted)] mr-1">
        {t("sandbox.missions.title")}:
      </span>
      {#each [{ done: missionLeftClick, label: t("sandbox.mission.leftClick") }, { done: missionRightClick, label: t("sandbox.mission.rightClick") }, { done: missionDrag, label: t("sandbox.mission.drag") }, { done: missionNudge, label: t("sandbox.mission.nudge") }] as mission, idx (idx)}
        <span
          class="inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition {mission.done
            ? 'border-emerald-500/40 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
            : 'border-[var(--site-border)] bg-[var(--site-bg-elevated)] text-[var(--site-text-muted)]'}"
        >
          <span>{mission.done ? "✓" : "○"}</span>
          <span>{mission.label}</span>
        </span>
      {/each}
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        class="site-btn h-8 px-3 text-xs {runtime ? '' : 'site-btn-primary'}"
        onclick={() => activateOverlay()}
      >
        <span>{runtime ? t("stage.cancelGrid") : t("stage.activate")}</span>
        <kbd
          class="rounded border border-current/25 px-1.5 py-0.5 font-mono text-[10px] opacity-80"
        >
          ;
        </kbd>
      </button>
      <button
        type="button"
        class="site-btn h-8 px-2.5 text-xs"
        onclick={resetDesktop}
      >
        {t("stage.resetSandbox")}
      </button>
    </div>
  </div>

  <!-- Simulated 16:9 Desktop Viewport -->
  <div
    bind:this={boardEl}
    class="relative aspect-[16/9] w-full select-none overflow-hidden rounded-2xl border border-[var(--site-border)] shadow-2xl"
    style="background: radial-gradient(circle at 18% 15%, #2b3248 0%, #171a26 48%, #0e1018 100%);"
  >
    <!-- Subtle Wallpaper Ambient Mesh -->
    <div
      class="pointer-events-none absolute -top-24 -right-24 h-72 w-72 rounded-full opacity-25 blur-3xl"
      style="background: radial-gradient(circle, #60a5fa, transparent 70%);"
    ></div>
    <div
      class="pointer-events-none absolute -bottom-24 -left-16 h-72 w-72 rounded-full opacity-20 blur-3xl"
      style="background: radial-gradient(circle, #a78bfa, transparent 70%);"
    ></div>

    <!-- Mock Top System Menu Bar -->
    <div
      class="relative z-10 flex h-[6.5%] items-center justify-between border-b border-white/10 bg-black/35 px-4 text-[11px] font-medium text-white/85 backdrop-blur-md"
    >
      <div class="flex items-center gap-3">
        <span class="font-bold tracking-tight text-white">Clickey</span>
        <span class="hidden sm:inline text-white/55">File</span>
        <span class="hidden sm:inline text-white/55">Edit</span>
        <span class="hidden sm:inline text-white/55">View</span>
      </div>
      <div class="flex items-center gap-3">
        <span
          class="inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-white/10 px-2 py-0.5 text-[10px]"
        >
          <span
            class="h-1.5 w-1.5 rounded-full {runtime
              ? 'bg-emerald-400'
              : 'bg-zinc-400'}"
          ></span>
          <span>{actionLabel(activeAction, dragStartPoint)}</span>
        </span>
        <span class="font-mono text-white/65">09:41</span>
      </div>
    </div>

    <!-- Mock App Window Inside Desktop -->
    <div
      class="relative z-10 flex h-[93.5%] items-center justify-center p-[3.2%]"
    >
      <div
        class="flex h-full w-full flex-col overflow-hidden rounded-xl border border-white/15 text-zinc-100 shadow-[0_24px_60px_rgba(0,0,0,0.55)] backdrop-blur-xl"
        style="background:rgba(20,22,31,0.92);"
      >
        <!-- Window Titlebar -->
        <div
          class="flex items-center justify-between border-b border-white/10 bg-white/[0.03] px-4 py-2.5"
        >
          <div class="flex items-center gap-3">
            <div class="flex items-center gap-1.5">
              <span class="h-2.5 w-2.5 rounded-full bg-rose-400/85"></span>
              <span class="h-2.5 w-2.5 rounded-full bg-amber-400/85"></span>
              <span class="h-2.5 w-2.5 rounded-full bg-emerald-400/85"></span>
            </div>
            <div class="flex items-baseline gap-2">
              <span
                class="text-xs sm:text-sm font-semibold tracking-tight text-white"
              >
                {t("sandbox.app.title")}
              </span>
              <span class="hidden md:inline text-[11px] text-zinc-400">
                {t("sandbox.app.subtitle")}
              </span>
            </div>
          </div>

          <div class="flex items-center gap-2">
            <!-- Precision Counter -->
            <div
              class="hidden sm:flex items-center gap-1 rounded-lg border border-white/10 bg-white/[0.04] px-2 py-1 text-[11px]"
            >
              <button
                type="button"
                data-sandbox-target="btn-dec"
                class="flex h-5 w-5 items-center justify-center rounded bg-white/10 font-mono font-bold hover:bg-white/20"
                onclick={() => {
                  clickCounter = Math.max(0, clickCounter - 1);
                }}
              >
                −
              </button>
              <span
                class="min-w-[1.5rem] text-center font-mono font-semibold text-white"
              >
                {clickCounter}
              </span>
              <button
                type="button"
                data-sandbox-target="btn-inc"
                class="flex h-5 w-5 items-center justify-center rounded bg-white/10 font-mono font-bold hover:bg-white/20"
                onclick={() => {
                  clickCounter += 1;
                }}
              >
                +
              </button>
            </div>

            <!-- Star Button -->
            <button
              type="button"
              data-sandbox-target="btn-star"
              class="inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition {isStarred
                ? 'border-amber-400/50 bg-amber-400/15 text-amber-300'
                : 'border-white/15 bg-white/[0.05] text-zinc-200 hover:bg-white/10'}"
              onclick={() => {
                isStarred = !isStarred;
              }}
            >
              <span>{isStarred ? "★" : "☆"}</span>
              <span
                >{isStarred
                  ? t("sandbox.app.starred")
                  : t("sandbox.app.star")}</span
              >
            </button>
          </div>
        </div>

        <!-- Main Split Workspace -->
        <div class="grid flex-1 grid-cols-12 gap-3 p-3.5 overflow-hidden">
          <!-- Left Pane: Filterable Checklist + Right-Click File Card -->
          <div
            class="col-span-5 flex flex-col justify-between gap-2.5 overflow-hidden"
          >
            <div class="space-y-2.5">
              <!-- Filter Tabs -->
              <div
                class="inline-flex rounded-lg border border-white/10 bg-black/25 p-0.5 text-[11px]"
              >
                {#each [{ id: "all", label: t("sandbox.app.filterAll") }, { id: "todo", label: t("sandbox.app.filterTodo") }, { id: "done", label: t("sandbox.app.filterDone") }] as tab (tab.id)}
                  <button
                    type="button"
                    data-sandbox-target={`filter-${tab.id}`}
                    class="rounded-md px-2.5 py-1 font-medium transition {activeFilter ===
                    tab.id
                      ? 'bg-white text-zinc-950'
                      : 'text-zinc-400 hover:text-white'}"
                    onclick={() => {
                      activeFilter = tab.id as FilterTab;
                    }}
                  >
                    {tab.label}
                  </button>
                {/each}
              </div>

              <!-- Checklist Tasks -->
              <div class="space-y-1.5">
                {#each filteredTasks as task (task.id)}
                  <button
                    type="button"
                    data-sandbox-target={task.id}
                    class="flex w-full items-center gap-2.5 rounded-lg border px-3 py-2 text-left text-xs transition {task.done
                      ? 'border-emerald-400/30 bg-emerald-500/10 text-emerald-200'
                      : 'border-white/10 bg-white/[0.04] text-zinc-100 hover:bg-white/[0.07]'}"
                    onclick={() => {
                      tasks = tasks.map((item) =>
                        item.id === task.id
                          ? { ...item, done: !item.done }
                          : item,
                      );
                    }}
                  >
                    <span
                      class="flex h-4 w-4 shrink-0 items-center justify-center rounded border text-[10px] font-bold {task.done
                        ? 'border-emerald-400 bg-emerald-400 text-zinc-950'
                        : 'border-zinc-500'}"
                    >
                      {task.done ? "✓" : ""}
                    </span>
                    <span
                      class="truncate {task.done
                        ? 'line-through opacity-75'
                        : ''}"
                    >
                      {t(task.labelKey)}
                    </span>
                  </button>
                {/each}
              </div>
            </div>

            <!-- Right-click Target File Card -->
            <div
              data-sandbox-target="context-card"
              role="button"
              tabindex="-1"
              class="rounded-lg border border-sky-400/25 bg-sky-500/[0.07] px-3 py-2.5 transition hover:border-sky-400/45"
              oncontextmenu={(event) => {
                event.preventDefault();
                contextMenuPos = { x: 260, y: 460 };
              }}
            >
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2 min-w-0">
                  <span class="text-sky-300 text-xs font-mono">MD</span>
                  <span class="truncate text-xs font-semibold text-white">
                    {t("sandbox.app.contextCardTitle")}
                  </span>
                </div>
                <div class="flex items-center gap-1">
                  {#if filePinned}
                    <span
                      class="rounded bg-amber-400/20 px-1.5 py-0.5 text-[10px] font-semibold text-amber-300"
                    >
                      PIN
                    </span>
                  {/if}
                  {#if fileReviewed}
                    <span
                      class="rounded bg-emerald-400/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-300"
                    >
                      OK
                    </span>
                  {/if}
                </div>
              </div>
              <p class="mt-1 truncate text-[10px] text-zinc-400">
                {t("sandbox.app.contextCardSub")}
              </p>
            </div>
          </div>

          <!-- Right Pane: Two-Column Drag & Drop Kanban -->
          <div class="col-span-7 grid grid-cols-2 gap-3 overflow-hidden">
            <!-- In Progress Column -->
            <div
              data-sandbox-target="drop-todo"
              class="flex flex-col rounded-xl border border-white/10 bg-white/[0.025] p-3"
            >
              <div class="mb-2.5 flex items-center justify-between">
                <span
                  class="text-[11px] font-semibold uppercase tracking-wider text-zinc-400"
                >
                  {t("sandbox.app.todoCol")}
                </span>
                <span
                  class="rounded-full bg-white/10 px-2 py-0.5 font-mono text-[10px] text-zinc-300"
                >
                  {cardLocation === "todo" ? 1 : 0}
                </span>
              </div>

              {#if cardLocation === "todo"}
                <div
                  data-sandbox-target="drag-card"
                  class="rounded-xl border border-indigo-400/35 bg-gradient-to-br from-indigo-500/20 to-slate-800/70 p-3 shadow-lg transition {draggingGhostPos
                    ? 'opacity-30'
                    : ''}"
                >
                  <div class="flex items-center justify-between gap-2">
                    <span
                      class="rounded bg-indigo-400/20 px-1.5 py-0.5 text-[10px] font-semibold text-indigo-200"
                    >
                      DRAG
                    </span>
                    <span class="text-[10px] font-mono text-zinc-400">#12</span>
                  </div>
                  <div class="mt-2 text-xs font-semibold text-white">
                    {t("sandbox.app.dragCardTitle")}
                  </div>
                  <p class="mt-1 text-[10px] leading-relaxed text-zinc-300/80">
                    {t("sandbox.app.dragCardSub")}
                  </p>
                </div>
              {:else}
                <div
                  class="flex flex-1 items-center justify-center rounded-lg border border-dashed border-white/10 p-3 text-center text-[11px] text-zinc-500"
                >
                  —
                </div>
              {/if}
            </div>

            <!-- Done Column Drop Target -->
            <div
              data-sandbox-target="drop-done"
              class="flex flex-col rounded-xl border p-3 transition {cardLocation ===
              'done'
                ? 'border-emerald-400/35 bg-emerald-500/[0.06]'
                : 'border-dashed border-white/20 bg-white/[0.02]'}"
            >
              <div class="mb-2.5 flex items-center justify-between">
                <span
                  class="text-[11px] font-semibold uppercase tracking-wider text-emerald-300/85"
                >
                  {t("sandbox.app.doneCol")}
                </span>
                <span
                  class="rounded-full bg-emerald-400/15 px-2 py-0.5 font-mono text-[10px] text-emerald-300"
                >
                  {cardLocation === "done" ? 1 : 0}
                </span>
              </div>

              {#if cardLocation === "done"}
                <div
                  data-sandbox-target="drag-card"
                  class="rounded-xl border border-emerald-400/50 bg-emerald-500/15 p-3 shadow-lg transition {draggingGhostPos
                    ? 'opacity-30'
                    : ''}"
                >
                  <div class="flex items-center justify-between gap-2">
                    <span
                      class="rounded bg-emerald-400/25 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-200"
                    >
                      DONE
                    </span>
                    <span class="text-[10px] font-mono text-emerald-200/80"
                      >✓</span
                    >
                  </div>
                  <div class="mt-2 text-xs font-semibold text-white">
                    {t("sandbox.app.dragCardTitle")}
                  </div>
                  <p
                    class="mt-1 text-[10px] leading-relaxed text-emerald-200/80"
                  >
                    {t("sandbox.app.dragCardDoneSub")}
                  </p>
                </div>
              {:else}
                <div
                  class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-white/12 p-3 text-center text-[11px] text-zinc-400"
                >
                  <span>{t("sandbox.app.dropHint")}</span>
                </div>
              {/if}
            </div>
          </div>
        </div>

        <!-- Window Footer Status -->
        <div
          class="flex items-center justify-between border-t border-white/10 bg-black/25 px-4 py-1.5 text-[10px] text-zinc-400"
        >
          <span>
            {t("sandbox.app.lastEvent")}:
            <span class="font-mono text-zinc-200 ml-1">
              {lastEventText || t("sandbox.app.lastEventNone")}
            </span>
          </span>
          <span class="font-mono">1200 × 675</span>
        </div>
      </div>
    </div>

    <!-- Simulated Floating Right-Click Context Menu -->
    {#if contextMenuPos}
      <div
        class="absolute z-20 w-44 overflow-hidden rounded-xl border border-white/15 bg-zinc-900/95 p-1 text-xs text-zinc-100 shadow-2xl backdrop-blur-xl"
        style={`left:${(contextMenuPos.x / SANDBOX_REGION.width) * 100}%;top:${(contextMenuPos.y / SANDBOX_REGION.height) * 100}%;`}
      >
        <button
          type="button"
          data-sandbox-target="menu-pin"
          class="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left hover:bg-white/10"
          onclick={() => {
            filePinned = !filePinned;
            contextMenuPos = null;
          }}
        >
          <span>
            {filePinned
              ? t("sandbox.app.menuPinned")
              : t("sandbox.app.menuPin")}
          </span>
          <span class="text-[10px] text-zinc-400">★</span>
        </button>
        <button
          type="button"
          data-sandbox-target="menu-mark"
          class="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left hover:bg-white/10"
          onclick={() => {
            fileReviewed = !fileReviewed;
            contextMenuPos = null;
          }}
        >
          <span>{t("sandbox.app.menuMark")}</span>
          <span class="text-[10px] text-emerald-400">✓</span>
        </button>
        <div class="my-1 border-t border-white/10"></div>
        <button
          type="button"
          data-sandbox-target="menu-close"
          class="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-zinc-400 hover:bg-white/10 hover:text-white"
          onclick={() => {
            contextMenuPos = null;
          }}
        >
          <span>{t("sandbox.app.menuClose")}</span>
          <span class="text-[10px]">Esc</span>
        </button>
      </div>
    {/if}

    <!-- Floating Dragged Card Ghost -->
    {#if draggingGhostPos}
      <div
        class="pointer-events-none absolute z-20 w-[23%] -translate-x-1/2 -translate-y-1/2 rotate-2 rounded-xl border border-indigo-300/70 p-2.5 text-white shadow-[0_20px_50px_rgba(0,0,0,0.65)]"
        style={`left:${(draggingGhostPos.x / SANDBOX_REGION.width) * 100}%;top:${(draggingGhostPos.y / SANDBOX_REGION.height) * 100}%;background:linear-gradient(135deg, rgba(49,46,129,0.96), rgba(24,27,48,0.96));`}
      >
        <div class="text-[10px] font-semibold text-indigo-300">DRAGGING</div>
        <div class="mt-0.5 text-xs font-semibold truncate">
          {t("sandbox.app.dragCardTitle")}
        </div>
      </div>
    {/if}

    <!-- Click Ripple Animations -->
    {#each ripples as ripple (ripple.id)}
      <div
        class="sandbox-ripple pointer-events-none absolute z-25 -translate-x-1/2 -translate-y-1/2 rounded-full border-2"
        style={`left:${(ripple.x / SANDBOX_REGION.width) * 100}%;top:${(ripple.y / SANDBOX_REGION.height) * 100}%;border-color:${
          ripple.action === "right"
            ? "#38bdf8"
            : ripple.action === "drag"
              ? "#34d399"
              : "#ffffff"
        };`}
      ></div>
    {/each}

    <!-- Real Clickey Canvas Overlay -->
    <div class="pointer-events-none absolute inset-0 z-30">
      <OverlayCanvas
        {config}
        {runtime}
        baseRegion={SANDBOX_REGION}
        {displayRegion}
        {activeAction}
        {dragStartPoint}
        {actionHintText}
        {actionHintOpacity}
        showCenterReticle={true}
      />
    </div>

    <!-- Crisp Virtual Mouse Pointer -->
    {#if pointerVisible}
      <div
        class="pointer-events-none absolute z-40"
        style={`left:${(pointerPos.x / SANDBOX_REGION.width) * 100}%;top:${(pointerPos.y / SANDBOX_REGION.height) * 100}%;transform:translate(-3px,-2px) scale(${pointerGrabbing ? 0.92 : 1});`}
      >
        <svg
          width="24"
          height="24"
          viewBox="0 0 24 24"
          fill="none"
          class="drop-shadow-[0_3px_6px_rgba(0,0,0,0.55)]"
        >
          <path
            d="M4 3L18.5 11.4L11.7 13.1L8.9 19.6L4 3Z"
            fill={pointerGrabbing ? "#818cf8" : "#ffffff"}
            stroke="#09090b"
            stroke-width="1.6"
            stroke-linejoin="round"
          />
        </svg>
      </div>
    {/if}
  </div>

  <!-- Live Keystroke & Layer HUD Strip -->
  <div
    class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--site-border)] bg-[var(--site-bg-elevated)] px-3.5 py-2.5 text-xs"
  >
    <div class="flex items-center gap-2 min-w-0">
      <span
        class="h-2 w-2 shrink-0 rounded-full {isDemoRunning
          ? 'bg-indigo-500'
          : runtime
            ? 'bg-emerald-500'
            : 'bg-zinc-400'}"
      ></span>
      <span class="truncate text-[var(--site-text-secondary)]">
        {#if isDemoRunning}
          {t("sandbox.hint.demo")}
        {:else if runtime && activeAction === "drag" && dragStartPoint}
          {t("sandbox.hint.dragEnd")}
        {:else if runtime}
          {t("sandbox.hint.active")}
        {:else}
          {t("sandbox.hint.idle")}
        {/if}
      </span>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      {#if currentStep}
        <span
          class="rounded-md bg-[var(--site-bg-subtle)] px-2 py-0.5 text-[11px] font-semibold text-[var(--site-text-secondary)]"
        >
          {#if currentStep.mode === "combo" && currentStep.stage === 0}
            {t("hud.layerComboCol", { layer: currentStep.layerIndex + 1 })}
          {:else if currentStep.mode === "combo"}
            {t("hud.layerComboRow", { layer: currentStep.layerIndex + 1 })}
          {:else}
            {t("hud.layerSingle", { layer: currentStep.layerIndex + 1 })}
          {/if}
        </span>
      {/if}

      <div class="flex items-center gap-1">
        {#if keyTrail.length > 0}
          {#each keyTrail as keyLabel, idx (idx)}
            <kbd class="site-kbd">{keyLabel}</kbd>
          {/each}
        {:else}
          <span class="text-[11px] text-[var(--site-text-muted)]">
            {t("hud.keysEmpty")}
          </span>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .sandbox-ripple {
    width: 14px;
    height: 14px;
    animation: sandbox-ripple-out 500ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  @keyframes sandbox-ripple-out {
    0% {
      width: 12px;
      height: 12px;
      opacity: 0.95;
    }
    100% {
      width: 56px;
      height: 56px;
      opacity: 0;
    }
  }
</style>
