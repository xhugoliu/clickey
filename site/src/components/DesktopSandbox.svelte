<script lang="ts">
  import { onMount, untrack } from "svelte";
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
    pinned?: boolean;
  };

  let {
    locale,
    config,
    isActive = true,
    autoStartDemo = true,
    onDemoStateChange,
    onOverlayStateChange,
  } = $props<{
    locale: SiteLocale;
    config: AppConfig;
    isActive?: boolean;
    autoStartDemo?: boolean;
    onDemoStateChange?: (running: boolean) => void;
    onOverlayStateChange?: (open: boolean) => void;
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
  let contextTargetId = $state<string>("task-2");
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

  function flashActionHint(label: string, durationMs = 780) {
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
    const duration = 80;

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
    }, 400);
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
      if (targetId?.startsWith("task-")) {
        contextTargetId = targetId;
      }
      contextMenuPos = {
        x: Math.min(point.x, SANDBOX_REGION.width - 200),
        y: Math.min(point.y, SANDBOX_REGION.height - 150),
      };
      missionRightClick = true;
      return;
    }

    if (action === "middle") {
      lastEventText = t("sandbox.app.eventMiddle", { x: point.x, y: point.y });
      clickCounter += 1;
      return;
    }

    lastEventText = t("sandbox.app.eventLeft", { x: point.x, y: point.y });

    if (targetId === "menu-pin") {
      tasks = tasks.map((item) =>
        item.id === contextTargetId ? { ...item, pinned: !item.pinned } : item,
      );
      contextMenuPos = null;
      return;
    }
    if (targetId === "menu-mark") {
      tasks = tasks.map((item) =>
        item.id === contextTargetId ? { ...item, done: !item.done } : item,
      );
      contextMenuPos = null;
      return;
    }
    if (targetId === "menu-close") {
      contextMenuPos = null;
      return;
    }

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
  }

  async function executeAction(
    point: Point,
    action: MouseAction,
    dragStart: Point | null,
    completedNudgeDirect: boolean,
  ) {
    if (completedNudgeDirect) {
      missionNudge = true;
    }

    if (action === "drag" && dragStart) {
      const startTarget = findTargetIdAt(dragStart);
      const pickedCard = startTarget === "drag-card";

      await animatePointerMove(pointerPos, dragStart, 160);
      pointerGrabbing = true;
      spawnRipple(dragStart, "left");
      if (pickedCard) {
        draggingGhostPos = { ...dragStart };
      }

      await animatePointerMove(dragStart, point, 240, (pos) => {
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

    await animatePointerMove(pointerPos, point, 190);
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
    onOverlayStateChange?.(true);
    flashActionHint(actionLabel(activeAction, null), 780);
  }

  export function closeOverlay() {
    clearActionHintTimer();
    actionHintOpacity = 0;
    runtime = null;
    displayRegion = null;
    dragStartPoint = null;
    usedNudgeInSession = false;
    onOverlayStateChange?.(false);
  }

  export function resetDesktop() {
    stopAutoDemo();
    cancelPointerAnim();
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
    contextTargetId = "task-2";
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

  export function takeOverAndReset(openGrid = false) {
    resetDesktop();
    if (openGrid) {
      activateOverlay();
    }
  }

  function processOverlayKey(key: string) {
    if (!runtime) {
      return;
    }

    const normalized = normalizeKeyCode(key);

    if (normalized === normalizeKeyCode(config.hotkeys.controls.switchAction)) {
      const idx = ACTION_ORDER.indexOf(activeAction);
      activeAction = ACTION_ORDER[(idx + 1) % ACTION_ORDER.length] ?? "left";
      if (activeAction !== "drag") {
        dragStartPoint = null;
      }
      pushKey("Enter");
      flashActionHint(actionLabel(activeAction, dragStartPoint), 800);
      return;
    }

    if (
      activeAction === "drag" &&
      dragStartPoint &&
      runtime.history.length === 0 &&
      normalized === normalizeKeyCode(config.hotkeys.controls.undo)
    ) {
      dragStartPoint = null;
      pushKey("⌫");
      flashActionHint(actionLabel("drag", null), 800);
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
      const completedNudgeDirect = usedNudgeInSession && wasDirectSpace;

      if (activeAction === "drag" && !dragStartPoint) {
        if (completedNudgeDirect) {
          missionNudge = true;
        }
        dragStartPoint = result.clickPoint;
        usedNudgeInSession = false;
        const nextState = createInitialState(config, SANDBOX_REGION);
        runtime = nextState;
        animateRegionTo(nextState.region);
        flashActionHint(actionLabel("drag", dragStartPoint), 860);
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
        completedNudgeDirect,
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
        takeOverAndReset(true);
        return;
      }
      activateOverlay();
      return;
    }

    if (isDemoRunning && !event.metaKey && !event.ctrlKey && !event.altKey) {
      takeOverAndReset(false);
      return;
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

    if (!(await sleep(120, token))) return;

    while (!token.cancelled) {
      // Beat 1: Brisk precision Left-click on Task 1
      const task1Center = getElementVirtualCenter("task-1") ?? {
        x: 265,
        y: 256,
      };
      const task1Plan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        task1Center,
      );

      activateOverlay(true);
      if (!(await sleep(340, token))) break;

      for (const k of task1Plan.keys) {
        processOverlayKey(k);
        if (!(await sleep(240, token))) break;
      }
      if (token.cancelled) break;
      if (!(await sleep(480, token))) break;

      // Beat 2: Right-click on Task 2 -> Context Menu (using Space direct)
      const task2Center = getElementVirtualCenter("task-2") ?? {
        x: 265,
        y: 312,
      };
      const task2Plan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        task2Center,
        2,
      );

      activateOverlay(true);
      if (!(await sleep(240, token))) break;
      processOverlayKey("Enter");
      if (!(await sleep(280, token))) break;

      for (const k of task2Plan.keys) {
        processOverlayKey(k);
        if (!(await sleep(220, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(620, token))) break;
      contextMenuPos = null;

      // Beat 3: Two-phase Drag card to Done with Space direct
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
      const endMaxSteps = config.layers[0]?.mode === "combo" ? 1 : 2;
      const endPlan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        doneCenter,
        endMaxSteps,
      );

      activateOverlay(true);
      if (!(await sleep(200, token))) break;
      for (let i = 0; i < 4; i += 1) {
        processOverlayKey("Enter");
        if (!(await sleep(80, token))) break;
      }
      if (token.cancelled) break;
      if (!(await sleep(280, token))) break;

      for (const k of startPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(200, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(340, token))) break;

      for (const k of endPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(200, token))) break;
      }
      if (runtime) {
        processOverlayKey(" ");
      }
      if (!(await sleep(620, token))) break;

      // Beat 4: Arrow nudge + Space direct onto Star button
      const starCenter = getElementVirtualCenter("btn-star") ?? {
        x: 985,
        y: 120,
      };
      const starPlan = resolveKeysForPoint(
        config,
        SANDBOX_REGION,
        starCenter,
        2,
      );

      activateOverlay(true);
      if (!(await sleep(220, token))) break;

      for (const k of starPlan.keys) {
        processOverlayKey(k);
        if (!(await sleep(200, token))) break;
      }
      if (runtime) {
        const nudgeKey =
          starCenter.x >= starPlan.landingPoint.x ? "ArrowRight" : "ArrowLeft";
        processOverlayKey(nudgeKey);
        if (!(await sleep(180, token))) break;
        processOverlayKey(" ");
      }
      if (!(await sleep(880, token))) break;

      activeFilter = "all";
      tasks = tasks.map((item) => ({ ...item, done: false, pinned: false }));
      cardLocation = "todo";
      isStarred = false;
      contextMenuPos = null;
      missionLeftClick = false;
      missionRightClick = false;
      missionDrag = false;
      missionNudge = false;
      if (!(await sleep(280, token))) break;
    }

    if (demoAbort === token) {
      isDemoRunning = false;
      onDemoStateChange?.(false);
    }
  }

  let lastConfigRef = untrack(() => config);

  onMount(() => {
    if (autoStartDemo && isActive) {
      void startAutoDemo();
    }
  });

  $effect(() => {
    const nextConfig = config;
    if (nextConfig === lastConfigRef) {
      return;
    }
    lastConfigRef = nextConfig;
    untrack(() => {
      if (isDemoRunning) {
        stopAutoDemo();
        void startAutoDemo();
      } else if (runtime) {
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

<div class="space-y-2.5">
  <!-- Quiet Inline Missions Strip (borderless text on paper, zero pill boxes) -->
  <div
    class="flex flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-[var(--ink-quiet)]"
  >
    <span class="font-mono text-[10px] uppercase tracking-[0.08em]">
      {t("sandbox.missions.title")}
    </span>
    {#each [{ done: missionLeftClick, label: t("sandbox.mission.leftClick") }, { done: missionRightClick, label: t("sandbox.mission.rightClick") }, { done: missionDrag, label: t("sandbox.mission.drag") }, { done: missionNudge, label: t("sandbox.mission.nudge") }] as mission, idx (idx)}
      <span
        class="inline-flex items-center gap-1 transition {mission.done
          ? 'font-medium text-[#222222]'
          : ''}"
      >
        <span class="font-mono text-[10px]">{mission.done ? "✓" : "○"}</span>
        <span>{mission.label}</span>
      </span>
    {/each}
  </div>

  <!-- Light Paper Simulated 16:9 Desktop Viewport (single clean frame directly on paper) -->
  <div
    bind:this={boardEl}
    class="relative aspect-[16/9] w-full select-none overflow-hidden rounded-[4px] border border-[#cccccc]"
    style="background:#e6e6e6;"
  >
    <!-- Subtle architectural drafting paper texture -->
    <div
      class="pointer-events-none absolute inset-0"
      style="background-image:linear-gradient(to right, rgba(0,0,0,0.032) 1px, transparent 1px), linear-gradient(to bottom, rgba(0,0,0,0.032) 1px, transparent 1px);background-size:48px 48px;"
    ></div>

    <!-- Mock Light System Menu Bar -->
    <div
      class="relative z-10 flex h-[6.2%] items-center justify-between border-b border-[#d4d4d4] bg-[#f4f4f4]/95 px-4 text-[11px] text-[#444444]"
    >
      <div class="flex items-center gap-3.5">
        <span class="font-semibold tracking-tight text-[#222222]">Clickey</span>
        <span class="hidden sm:inline text-[#777777]">File</span>
        <span class="hidden sm:inline text-[#777777]">Edit</span>
        <span class="hidden sm:inline text-[#777777]">View</span>
      </div>
      <div class="flex items-center gap-3.5 font-mono text-[10px]">
        <span class="inline-flex items-center gap-1.5 text-[#444444]">
          <span
            class="h-1.5 w-1.5 rounded-full {runtime
              ? 'bg-[#2c2c2c]'
              : 'bg-[#b5b5b5]'}"
          ></span>
          <span>{actionLabel(activeAction, dragStartPoint)}</span>
        </span>
        <span class="text-[#777777]">09:41</span>
      </div>
    </div>

    <!-- Mock Light App Window Inside Desktop -->
    <div
      class="relative z-10 flex h-[93.8%] items-center justify-center p-[3.2%]"
    >
      <div
        class="flex h-full w-full flex-col overflow-hidden rounded-[6px] border border-[#cfcfcf] bg-[#ffffff] text-[#2c2c2c] shadow-[0_16px_38px_rgba(0,0,0,0.07)]"
      >
        <!-- Window Titlebar -->
        <div
          class="flex items-center justify-between border-b border-[#e6e6e6] bg-[#f8f8f8] px-4 py-2.5"
        >
          <div class="flex items-center gap-3">
            <div class="flex items-center gap-1.5">
              <span class="h-2.5 w-2.5 rounded-full bg-[#cccccc]"></span>
              <span class="h-2.5 w-2.5 rounded-full bg-[#bdbdbd]"></span>
              <span class="h-2.5 w-2.5 rounded-full bg-[#aaaaaa]"></span>
            </div>
            <span
              class="text-xs sm:text-sm font-medium tracking-tight text-[#222222]"
            >
              {t("sandbox.app.title")}
            </span>
          </div>

          <div class="flex items-center gap-3 text-[11px]">
            <div
              class="hidden sm:flex items-center gap-1.5 font-mono text-[#555555]"
            >
              <button
                type="button"
                data-sandbox-target="btn-dec"
                class="flex h-5 w-5 items-center justify-center rounded-[2px] hover:bg-[#eaeaea]"
                onclick={() => {
                  clickCounter = Math.max(0, clickCounter - 1);
                }}
              >
                −
              </button>
              <span
                class="min-w-[1.2rem] text-center font-medium text-[#222222]"
              >
                {clickCounter}
              </span>
              <button
                type="button"
                data-sandbox-target="btn-inc"
                class="flex h-5 w-5 items-center justify-center rounded-[2px] hover:bg-[#eaeaea]"
                onclick={() => {
                  clickCounter += 1;
                }}
              >
                +
              </button>
            </div>

            <button
              type="button"
              data-sandbox-target="btn-star"
              class="inline-flex items-center gap-1 rounded-[3px] px-2 py-0.5 text-[11px] font-medium transition {isStarred
                ? 'bg-[#333333] text-[#fafafa]'
                : 'text-[#555555] hover:bg-[#eaeaea]'}"
              onclick={() => {
                isStarred = !isStarred;
              }}
            >
              <span>{isStarred ? "★" : "☆"}</span>
              <span>
                {isStarred ? t("sandbox.app.starred") : t("sandbox.app.star")}
              </span>
            </button>
          </div>
        </div>

        <!-- Main Split Workspace (hairline split, minimal nesting) -->
        <div class="grid flex-1 grid-cols-12 overflow-hidden">
          <!-- Left Pane: Hairline-Divided Checklist (supports Left & Right Click) -->
          <div
            class="col-span-5 flex flex-col border-r border-[#ebebeb] p-4 overflow-hidden"
          >
            <!-- Filter Tabs (flat underline, no outer container box) -->
            <div
              class="flex items-center gap-4 border-b border-[#ececec] pb-2 text-[11px]"
            >
              {#each [{ id: "all", label: t("sandbox.app.filterAll") }, { id: "todo", label: t("sandbox.app.filterTodo") }, { id: "done", label: t("sandbox.app.filterDone") }] as tab (tab.id)}
                <button
                  type="button"
                  data-sandbox-target={`filter-${tab.id}`}
                  class="pb-0.5 font-medium transition {activeFilter === tab.id
                    ? 'border-b border-[#222222] text-[#222222]'
                    : 'text-[#888888] hover:text-[#222222]'}"
                  onclick={() => {
                    activeFilter = tab.id as FilterTab;
                  }}
                >
                  {tab.label}
                </button>
              {/each}
            </div>

            <!-- Hairline Checklist Rows -->
            <div class="divide-y divide-[#efefef]">
              {#each filteredTasks as task (task.id)}
                <button
                  type="button"
                  data-sandbox-target={task.id}
                  class="flex w-full items-center justify-between gap-2.5 px-1 py-3 text-left text-xs transition hover:bg-[#fafafa]"
                  onclick={() => {
                    tasks = tasks.map((item) =>
                      item.id === task.id
                        ? { ...item, done: !item.done }
                        : item,
                    );
                  }}
                  oncontextmenu={(event) => {
                    event.preventDefault();
                    contextTargetId = task.id;
                    contextMenuPos = { x: 260, y: 290 };
                  }}
                >
                  <span class="flex min-w-0 items-center gap-2.5">
                    <span
                      class="flex h-4 w-4 shrink-0 items-center justify-center rounded-[2px] border text-[10px] font-bold {task.done
                        ? 'border-[#333333] bg-[#333333] text-[#ffffff]'
                        : 'border-[#bbbbbb] bg-[#ffffff]'}"
                    >
                      {task.done ? "✓" : ""}
                    </span>
                    <span
                      class="truncate {task.done
                        ? 'text-[#888888] line-through'
                        : 'text-[#2c2c2c]'}"
                    >
                      {t(task.labelKey)}
                    </span>
                  </span>
                  {#if task.pinned}
                    <span
                      class="shrink-0 font-mono text-[9px] font-medium uppercase tracking-wider text-[#666666]"
                    >
                      PIN
                    </span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>

          <!-- Right Pane: Clean Two-Column Drag & Drop Board (no double-nested boxes) -->
          <div class="col-span-7 grid grid-cols-2 gap-4 p-4 overflow-hidden">
            <!-- In Progress Column -->
            <div data-sandbox-target="drop-todo" class="flex flex-col">
              <div
                class="mb-3 flex items-center justify-between border-b border-[#ececec] pb-2"
              >
                <span
                  class="font-mono text-[10px] uppercase tracking-[0.1em] text-[#777777]"
                >
                  {t("sandbox.app.todoCol")}
                </span>
                <span class="font-mono text-[10px] text-[#888888]">
                  {cardLocation === "todo" ? 1 : 0}
                </span>
              </div>

              {#if cardLocation === "todo"}
                <div
                  data-sandbox-target="drag-card"
                  class="rounded-[4px] border border-[#cccccc] bg-[#fafafa] p-3.5 transition {draggingGhostPos
                    ? 'opacity-30'
                    : ''}"
                >
                  <div
                    class="flex items-center justify-between gap-2 font-mono text-[10px] text-[#777777]"
                  >
                    <span>DRAG · SPACE</span>
                    <span>#12</span>
                  </div>
                  <div class="mt-2 text-xs font-medium text-[#222222]">
                    {t("sandbox.app.dragCardTitle")}
                  </div>
                  <p class="mt-1 text-[10.5px] leading-relaxed text-[#777777]">
                    {t("sandbox.app.dragCardSub")}
                  </p>
                </div>
              {:else}
                <div
                  class="flex flex-1 items-center justify-center font-mono text-[11px] text-[#bbbbbb]"
                >
                  —
                </div>
              {/if}
            </div>

            <!-- Done Column Drop Target (single clean dashed surface) -->
            <div class="flex flex-col">
              <div
                class="mb-3 flex items-center justify-between border-b border-[#ececec] pb-2"
              >
                <span
                  class="font-mono text-[10px] uppercase tracking-[0.1em] text-[#444444]"
                >
                  {t("sandbox.app.doneCol")}
                </span>
                <span class="font-mono text-[10px] text-[#555555]">
                  {cardLocation === "done" ? 1 : 0}
                </span>
              </div>

              <div
                data-sandbox-target="drop-done"
                class="flex flex-1 flex-col rounded-[4px] border p-3.5 transition {cardLocation ===
                'done'
                  ? 'border-[#aaaaaa] bg-[#f6f6f6]'
                  : 'items-center justify-center border-dashed border-[#cccccc] bg-[#fcfcfc] text-center text-[11px] text-[#888888]'}"
              >
                {#if cardLocation === "done"}
                  <div data-sandbox-target="drag-card">
                    <div
                      class="flex items-center justify-between gap-2 font-mono text-[10px] text-[#555555]"
                    >
                      <span class="font-semibold text-[#222222]">DONE ✓</span>
                      <span>#12</span>
                    </div>
                    <div class="mt-2 text-xs font-medium text-[#222222]">
                      {t("sandbox.app.dragCardTitle")}
                    </div>
                    <p
                      class="mt-1 text-[10.5px] leading-relaxed text-[#666666]"
                    >
                      {t("sandbox.app.dragCardDoneSub")}
                    </p>
                  </div>
                {:else}
                  <span>{t("sandbox.app.dropHint")}</span>
                {/if}
              </div>
            </div>
          </div>
        </div>

        <!-- Window Footer Status -->
        <div
          class="flex items-center justify-between border-t border-[#ececec] bg-[#fafafa] px-4 py-1.5 font-mono text-[10px] text-[#888888]"
        >
          <span>
            {t("sandbox.app.lastEvent")}:
            <span class="ml-1 text-[#333333]">
              {lastEventText || t("sandbox.app.lastEventNone")}
            </span>
          </span>
          <span>1200 × 675</span>
        </div>
      </div>
    </div>

    <!-- Simulated Floating Right-Click Context Menu -->
    {#if contextMenuPos}
      <div
        class="absolute z-20 w-44 overflow-hidden rounded-[5px] border border-[#cccccc] bg-[#ffffff]/96 p-1 text-xs text-[#2c2c2c] shadow-[0_12px_30px_rgba(0,0,0,0.14)] backdrop-blur-md"
        style={`left:${(contextMenuPos.x / SANDBOX_REGION.width) * 100}%;top:${(contextMenuPos.y / SANDBOX_REGION.height) * 100}%;`}
      >
        <button
          type="button"
          data-sandbox-target="menu-pin"
          class="flex w-full items-center justify-between rounded-[3px] px-2.5 py-1.5 text-left hover:bg-[#eeeeee]"
          onclick={() => {
            tasks = tasks.map((item) =>
              item.id === contextTargetId
                ? { ...item, pinned: !item.pinned }
                : item,
            );
            contextMenuPos = null;
          }}
        >
          <span>{t("sandbox.app.menuPin")}</span>
          <span class="text-[10px] text-[#777777]">★</span>
        </button>
        <button
          type="button"
          data-sandbox-target="menu-mark"
          class="flex w-full items-center justify-between rounded-[3px] px-2.5 py-1.5 text-left hover:bg-[#eeeeee]"
          onclick={() => {
            tasks = tasks.map((item) =>
              item.id === contextTargetId
                ? { ...item, done: !item.done }
                : item,
            );
            contextMenuPos = null;
          }}
        >
          <span>{t("sandbox.app.menuMark")}</span>
          <span class="text-[10px] text-[#444444]">✓</span>
        </button>
        <div class="my-1 border-t border-[#e5e5e5]"></div>
        <button
          type="button"
          data-sandbox-target="menu-close"
          class="flex w-full items-center justify-between rounded-[3px] px-2.5 py-1.5 text-left text-[#777777] hover:bg-[#eeeeee] hover:text-[#222222]"
          onclick={() => {
            contextMenuPos = null;
          }}
        >
          <span>{t("sandbox.app.menuClose")}</span>
          <span class="font-mono text-[10px]">Esc</span>
        </button>
      </div>
    {/if}

    <!-- Floating Dragged Card Ghost -->
    {#if draggingGhostPos}
      <div
        class="pointer-events-none absolute z-20 w-[23%] -translate-x-1/2 -translate-y-1/2 rotate-1 rounded-[4px] border border-[#888888] bg-[#ffffff] p-3 text-[#222222] shadow-[0_18px_36px_rgba(0,0,0,0.18)]"
        style={`left:${(draggingGhostPos.x / SANDBOX_REGION.width) * 100}%;top:${(draggingGhostPos.y / SANDBOX_REGION.height) * 100}%;`}
      >
        <div
          class="font-mono text-[9px] font-medium tracking-wider text-[#666666]"
        >
          DRAGGING
        </div>
        <div class="mt-0.5 truncate text-xs font-medium">
          {t("sandbox.app.dragCardTitle")}
        </div>
      </div>
    {/if}

    <!-- Click Ripple Animations -->
    {#each ripples as ripple (ripple.id)}
      <div
        class="sandbox-ripple pointer-events-none absolute z-25 -translate-x-1/2 -translate-y-1/2 rounded-full border-2"
        style={`left:${(ripple.x / SANDBOX_REGION.width) * 100}%;top:${(ripple.y / SANDBOX_REGION.height) * 100}%;border-color:${
          ripple.action === "right" ? "#666666" : "#222222"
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

    <!-- Crisp Light-Mode Graphite Pointer -->
    <div
      class="pointer-events-none absolute z-40"
      style={`left:${(pointerPos.x / SANDBOX_REGION.width) * 100}%;top:${(pointerPos.y / SANDBOX_REGION.height) * 100}%;transform:translate(-3px,-2px) scale(${pointerGrabbing ? 0.92 : 1});`}
    >
      <svg
        width="24"
        height="24"
        viewBox="0 0 24 24"
        fill="none"
        class="drop-shadow-[0_2px_4px_rgba(0,0,0,0.28)]"
      >
        <path
          d="M4 3L18.5 11.4L11.7 13.1L8.9 19.6L4 3Z"
          fill={pointerGrabbing ? "#555555" : "#1c1c1c"}
          stroke="#ffffff"
          stroke-width="1.8"
          stroke-linejoin="round"
        />
      </svg>
    </div>

    <!-- Demo Mode Takeover Click-Catcher (resets desktop cleanly for hands-on use) -->
    {#if isDemoRunning}
      <button
        type="button"
        class="absolute inset-0 z-50 flex cursor-pointer items-end justify-end border-0 bg-transparent p-3.5 text-left"
        aria-label={t("sandbox.demoBadge")}
        onclick={() => takeOverAndReset(false)}
      >
        <span
          class="rounded-[4px] border border-[#bdbdbd] bg-[#fafafa]/95 px-2.5 py-1 font-mono text-[10.5px] font-medium text-[#2c2c2c] shadow-[0_4px_14px_rgba(0,0,0,0.12)] transition hover:border-[#333333] hover:bg-[#ffffff]"
        >
          {t("sandbox.demoBadge")}
        </span>
      </button>
    {/if}
  </div>

  <!-- Live Keystroke & Layer HUD Line (flat on paper, no redundant border box) -->
  <div class="flex flex-wrap items-center justify-between gap-3 text-xs">
    <div class="flex min-w-0 items-center gap-2">
      <span
        class="h-1.5 w-1.5 shrink-0 rounded-full {isDemoRunning
          ? 'bg-[#2c2c2c]'
          : runtime
            ? 'bg-[#444444]'
            : 'bg-[#b5b5b5]'}"
      ></span>
      <span class="truncate text-[var(--ink-secondary)]">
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
        <span class="font-mono text-[11px] text-[var(--ink-quiet)]">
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
          <span class="font-mono text-[11px] text-[var(--ink-quiet)]">
            {t("hud.keysEmpty")}
          </span>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .sandbox-ripple {
    width: 12px;
    height: 12px;
    animation: sandbox-ripple-out 400ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  @keyframes sandbox-ripple-out {
    0% {
      width: 10px;
      height: 10px;
      opacity: 0.85;
    }
    100% {
      width: 48px;
      height: 48px;
      opacity: 0;
    }
  }
</style>
