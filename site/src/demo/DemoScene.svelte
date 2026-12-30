<script lang="ts">
  import { applyKey, createInitialState } from "$lib/core";
  import type { MouseAction, Point, Region, RuntimeState } from "$lib/core";
  import OverlayCanvas from "../components/OverlayCanvas.svelte";
  import { createBaseSiteConfig } from "../lib/presets";
  import {
    clamp,
    easeInOutCubic,
    easeOutCubic,
    interpolateRegion,
    resolveKeysForPoint,
    sampleCurvedPath,
  } from "../lib/pointer-sim";

  const DEMO_REGION: Region = { x: 0, y: 0, width: 1200, height: 675 };
  const config = createBaseSiteConfig();

  // Exact target coordinates matching the fixed 1200x675 light workspace below
  const TASK1_TARGET: Point = { x: 265, y: 199 };
  const DRAG_CARD_TARGET: Point = { x: 678, y: 248 };
  const DONE_DROP_TARGET: Point = { x: 965, y: 252 };
  const IDLE_POINTER: Point = { x: 168, y: 552 };

  // Compute genuine key sequences & runtime states via the real Core Engine
  const clickPlan = resolveKeysForPoint(config, DEMO_REGION, TASK1_TARGET);
  const dragStartPlan = resolveKeysForPoint(
    config,
    DEMO_REGION,
    DRAG_CARD_TARGET,
    2,
  );
  const dragEndPlan = resolveKeysForPoint(
    config,
    DEMO_REGION,
    DONE_DROP_TARGET,
    2,
  );

  function buildStates(keys: string[]): RuntimeState[] {
    const states: RuntimeState[] = [];
    let current = createInitialState(config, DEMO_REGION);
    states.push(current);
    for (const key of keys) {
      const result = applyKey(config, current, key);
      current = result.state;
      states.push(current);
    }
    return states;
  }

  const clickStates = buildStates(clickPlan.keys);
  const dragStartStates = buildStates(dragStartPlan.keys);
  const dragEndStates = buildStates(dragEndPlan.keys);

  function fmtKey(key: string): string {
    if (key === " ") return "Space";
    return key.length === 1 ? key.toUpperCase() : key;
  }

  // Brisk daily-driver tempo (~2x faster than initial draft): 5.40s seamless loop
  const TOTAL_MS = 5400;

  let timeMs = $state(0);

  type DemoWindow = Window & {
    __DEMO_TOTAL_MS__?: number;
    __DEMO_SCHEDULE__?: Array<{ t: number; d: number }>;
    __setDemoTime?: (ms: number) => void;
  };

  function buildFrameSchedule(): Array<{ t: number; d: number }> {
    const segments: Array<{ start: number; end: number; stepMs: number }> = [
      { start: 0, end: 260, stepMs: 0 }, // Idle light desktop
      { start: 260, end: 340, stepMs: 40 }, // Overlay snap-in
      { start: 340, end: 560, stepMs: 0 }, // Read 15x15 grid + Left Click pill
      { start: 560, end: 680, stepMs: 40 }, // Action pill fade-out
      { start: 680, end: 760, stepMs: 40 }, // Column crop
      { start: 760, end: 940, stepMs: 0 }, // Hold column strip
      { start: 940, end: 1020, stepMs: 40 }, // Row crop -> Layer 2 3x5
      { start: 1020, end: 1240, stepMs: 0 }, // Hold Layer 2 over Task 1
      { start: 1240, end: 1760, stepMs: 35 }, // Overlay out + brisk Bezier glide + click ripple
      { start: 1760, end: 2240, stepMs: 0 }, // Hold checked Task 1
      { start: 2240, end: 2320, stepMs: 40 }, // Overlay snap-in for Scene 2
      { start: 2320, end: 2440, stepMs: 0 }, // Brief beat before Enter
      { start: 2440, end: 2520, stepMs: 40 }, // Enter -> Drag · Start
      { start: 2520, end: 2800, stepMs: 0 }, // Read Drag · Start
      { start: 2800, end: 2880, stepMs: 40 }, // Drag Start col crop
      { start: 2880, end: 3040, stepMs: 0 }, // Hold col strip
      { start: 3040, end: 3120, stepMs: 40 }, // Drag Start row crop
      { start: 3120, end: 3300, stepMs: 0 }, // Hold over card
      { start: 3300, end: 3400, stepMs: 50 }, // Space -> Drag · End reset + dashed line
      { start: 3400, end: 3720, stepMs: 0 }, // Read Drag · End + dashed preview
      { start: 3720, end: 3800, stepMs: 40 }, // Drag End col crop (dashed line moves)
      { start: 3800, end: 3960, stepMs: 0 }, // Hold col strip
      { start: 3960, end: 4040, stepMs: 40 }, // Drag End row crop onto Done zone
      { start: 4040, end: 4220, stepMs: 0 }, // Hold locked on Done zone
      { start: 4220, end: 4900, stepMs: 35 }, // Overlay out + glide + grab + drag + drop ripple
      { start: 4900, end: 5280, stepMs: 0 }, // Hold completed board
      { start: 5280, end: 5400, stepMs: 40 }, // Crisp loop reset fade
    ];

    const frames: Array<{ t: number; d: number }> = [];
    for (const seg of segments) {
      if (seg.stepMs <= 0) {
        frames.push({ t: seg.start, d: seg.end - seg.start });
      } else {
        let cursor = seg.start;
        while (cursor < seg.end) {
          const step = Math.min(seg.stepMs, seg.end - cursor);
          frames.push({ t: cursor, d: step });
          cursor += step;
        }
      }
    }
    return frames;
  }

  $effect(() => {
    const win = window as DemoWindow;
    win.__DEMO_TOTAL_MS__ = TOTAL_MS;
    win.__DEMO_SCHEDULE__ = buildFrameSchedule();
    win.__setDemoTime = (ms: number) => {
      timeMs = ((ms % TOTAL_MS) + TOTAL_MS) % TOTAL_MS;
    };
  });

  const scene = $derived.by(() => {
    const t = timeMs;

    let runtime: RuntimeState | null = null;
    let displayRegion: Region | null = null;
    let overlayOpacity = 0;
    let activeAction: MouseAction = "left";
    let dragStartPoint: Point | null = null;
    let actionHintText = "";
    let actionHintOpacity = 0;

    let pointerPos: Point = IDLE_POINTER;
    let pointerGrabbing = false;
    let ripple: { x: number; y: number; progress: number } | null = null;

    let task1Done = false;
    let task1Flash = 0;
    let cardState: "todo" | "dragging" | "done" = "todo";
    let dragGhostPos: Point | null = null;
    let doneFlash = 0;

    let hudPhase = "Ready";
    let hudKeys: Array<{ label: string; fresh: boolean }> = [];
    let resetVeilOpacity = 0;

    // --- Scene 1: Precision Left Click (0 .. 2240ms) ---
    if (t >= 260 && t < 1310) {
      activeAction = "left";
      if (t < 330) {
        overlayOpacity = easeOutCubic((t - 260) / 70);
      } else if (t >= 1240) {
        overlayOpacity = 1 - easeOutCubic((t - 1240) / 70);
      } else {
        overlayOpacity = 1;
      }

      if (t < 680) {
        runtime = clickStates[0];
        displayRegion = clickStates[0].region;
        hudPhase = "Layer 1 · Col";
        hudKeys = [{ label: "⌘ ;", fresh: t < 380 }];
        actionHintText = "Left Click";
        actionHintOpacity = t < 560 ? 1 : 1 - easeOutCubic((t - 560) / 110);
      } else if (t < 940) {
        runtime = clickStates[1];
        const p = clamp((t - 680) / 80, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[0].region,
          clickStates[1].region,
          p,
        );
        hudPhase = "Layer 1 · Row";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: t < 800 },
        ];
      } else if (t < 1240) {
        runtime = clickStates[2];
        const p = clamp((t - 940) / 80, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[1].region,
          clickStates[2].region,
          p,
        );
        hudPhase = "Layer 2 · 3×5";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: false },
          { label: fmtKey(clickPlan.keys[1]), fresh: t < 1060 },
        ];
      } else {
        runtime = clickStates[2];
        displayRegion = clickStates[2].region;
        hudPhase = "Left Click";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: false },
          { label: fmtKey(clickPlan.keys[1]), fresh: false },
          { label: fmtKey(clickPlan.keys[2] ?? "Space"), fresh: true },
        ];
      }
    }

    if (t >= 1260 && t < 2240) {
      const moveP = clamp((t - 1260) / 230, 0, 1);
      pointerPos = sampleCurvedPath(
        IDLE_POINTER,
        clickPlan.landingPoint,
        moveP,
        { curveSpread: 0.1, bendSign: -1 },
      );
      hudPhase = "Left Click";
      hudKeys = [
        { label: "⌘ ;", fresh: false },
        { label: fmtKey(clickPlan.keys[0]), fresh: false },
        { label: fmtKey(clickPlan.keys[1]), fresh: false },
        { label: fmtKey(clickPlan.keys[2] ?? "Space"), fresh: t < 1400 },
      ];
    }
    if (t >= 1490 && t < 1750) {
      ripple = {
        x: clickPlan.landingPoint.x,
        y: clickPlan.landingPoint.y,
        progress: clamp((t - 1490) / 260, 0, 1),
      };
    }
    if (t >= 1490 && t < 5350) {
      task1Done = true;
      task1Flash = clamp(1 - (t - 1490) / 260, 0, 1);
    }

    if (t >= 2240 && t < 4240) {
      pointerPos = clickPlan.landingPoint;
    }

    // --- Scene 2: Two-Phase Drag (2240 .. 5400ms) ---
    if (t >= 2240 && t < 4290) {
      if (t < 2310) {
        overlayOpacity = easeOutCubic((t - 2240) / 70);
      } else if (t >= 4220) {
        overlayOpacity = 1 - easeOutCubic((t - 4220) / 70);
      } else {
        overlayOpacity = 1;
      }

      if (t < 2440) {
        activeAction = "left";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Left Click";
        actionHintOpacity = 1;
        hudPhase = "Activate";
        hudKeys = [{ label: "⌘ ;", fresh: t < 2350 }];
      } else if (t < 2800) {
        activeAction = "drag";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Drag · Start";
        actionHintOpacity = t < 2700 ? 1 : 1 - easeOutCubic((t - 2700) / 100);
        hudPhase = "Mode · Drag";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: "Enter", fresh: t < 2560 },
        ];
      } else if (t < 3040) {
        activeAction = "drag";
        runtime = dragStartStates[1];
        const p = clamp((t - 2800) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[0].region,
          dragStartStates[1].region,
          p,
        );
        hudPhase = "Drag Start · Col";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(dragStartPlan.keys[0]), fresh: t < 2920 },
        ];
      } else if (t < 3300) {
        activeAction = "drag";
        runtime = dragStartStates[2];
        const p = clamp((t - 3040) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[1].region,
          dragStartStates[2].region,
          p,
        );
        hudPhase = "Drag Start · Row";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: t < 3160 },
        ];
      } else if (t < 3720) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[0];
        const p = clamp((t - 3300) / 90, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[2].region,
          dragEndStates[0].region,
          p,
        );
        actionHintText = "Drag · End";
        actionHintOpacity = t < 3620 ? 1 : 1 - easeOutCubic((t - 3620) / 100);
        hudPhase = "Drag · Phase 2";
        hudKeys = [
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: false },
          { label: "Space", fresh: t < 3420 },
        ];
      } else if (t < 3960) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[1];
        const p = clamp((t - 3720) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragEndStates[0].region,
          dragEndStates[1].region,
          p,
        );
        hudPhase = "Drag End · Col";
        hudKeys = [
          { label: "Space", fresh: false },
          { label: fmtKey(dragEndPlan.keys[0]), fresh: t < 3840 },
        ];
      } else if (t < 4220) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[2];
        const p = clamp((t - 3960) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragEndStates[1].region,
          dragEndStates[2].region,
          p,
        );
        hudPhase = "Drag End · Row";
        hudKeys = [
          { label: "Space", fresh: false },
          { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
          { label: fmtKey(dragEndPlan.keys[1]), fresh: t < 4080 },
        ];
      } else {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[2];
        displayRegion = dragEndStates[2].region;
        hudPhase = "Drag";
        hudKeys = [
          { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
          { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
          { label: "Space", fresh: true },
        ];
      }
    }

    if (t >= 4240 && t < 4390) {
      activeAction = "drag";
      const p = clamp((t - 4240) / 150, 0, 1);
      pointerPos = sampleCurvedPath(
        clickPlan.landingPoint,
        dragStartPlan.landingPoint,
        p,
        { curveSpread: 0.08, bendSign: -1 },
      );
      hudPhase = "Dragging";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: t < 4340 },
      ];
    } else if (t >= 4390 && t < 4650) {
      activeAction = "drag";
      const p = clamp((t - 4390) / 260, 0, 1);
      pointerPos = sampleCurvedPath(
        dragStartPlan.landingPoint,
        dragEndPlan.landingPoint,
        p,
        { curveSpread: 0.12, bendSign: -1 },
      );
      pointerGrabbing = true;
      cardState = "dragging";
      dragGhostPos = pointerPos;
      hudPhase = "Dragging";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: false },
      ];
    } else if (t >= 4650) {
      activeAction = "drag";
      pointerPos = dragEndPlan.landingPoint;
      cardState = "done";
      doneFlash = clamp(1 - (t - 4650) / 260, 0, 1);
      hudPhase = "Dropped";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: false },
      ];
      if (t < 4890) {
        ripple = {
          x: dragEndPlan.landingPoint.x,
          y: dragEndPlan.landingPoint.y,
          progress: clamp((t - 4650) / 240, 0, 1),
        };
      }
    }

    if (t >= 5280) {
      resetVeilOpacity = easeInOutCubic((t - 5280) / 120) * 0.75;
    }

    return {
      runtime,
      displayRegion,
      overlayOpacity,
      activeAction,
      dragStartPoint,
      actionHintText,
      actionHintOpacity,
      pointerPos,
      pointerGrabbing,
      ripple,
      task1Done,
      task1Flash,
      cardState,
      dragGhostPos,
      doneFlash,
      hudPhase,
      hudKeys,
      resetVeilOpacity,
    };
  });
</script>

<div
  class="relative select-none overflow-hidden"
  style="width:1200px;height:675px;background:#eaeaea;color:#2c2c2c;font-family:-apple-system,BlinkMacSystemFont,'SF Pro Text','Segoe UI',sans-serif;"
>
  <!-- Architectural Drafting Paper Grid -->
  <div
    class="pointer-events-none absolute inset-0"
    style="background-image:linear-gradient(to right, rgba(0,0,0,0.036) 1px, transparent 1px), linear-gradient(to bottom, rgba(0,0,0,0.036) 1px, transparent 1px);background-size:48px 48px;"
  ></div>

  <!-- Top Light System Menu Bar -->
  <div
    class="flex h-[34px] items-center justify-between border-b border-[#d4d4d4] bg-[#f5f5f5] px-5 text-[12px] text-[#444444]"
  >
    <div class="flex items-center gap-4">
      <div class="flex items-center gap-2 font-medium text-[#222222]">
        <svg
          width="15"
          height="15"
          viewBox="0 0 512 512"
          fill="none"
          aria-hidden="true"
        >
          <rect x="16" y="16" width="480" height="480" rx="92" fill="#E2E2E2" />
          <line
            x1="176"
            y1="88"
            x2="176"
            y2="424"
            stroke="#777777"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="336"
            y1="88"
            x2="336"
            y2="424"
            stroke="#777777"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="88"
            y1="176"
            x2="424"
            y2="176"
            stroke="#777777"
            stroke-width="56"
            stroke-linecap="round"
          />
          <line
            x1="88"
            y1="336"
            x2="424"
            y2="336"
            stroke="#777777"
            stroke-width="56"
            stroke-linecap="round"
          />
          <circle cx="256" cy="256" r="30" fill="#777777" />
        </svg>
        <span>Clickey</span>
      </div>
      <span class="text-[#7a7a7a]">File</span>
      <span class="text-[#7a7a7a]">Edit</span>
      <span class="text-[#7a7a7a]">Workspace</span>
    </div>
    <div class="flex items-center gap-3 text-[11px] text-[#666666]">
      <span
        class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#d4d4d4] bg-[#ffffff] px-2.5 py-0.5 font-mono text-[10px] text-[#333333]"
      >
        <span
          class="h-1.5 w-1.5 rounded-full"
          style={`background:${scene.runtime ? "#222222" : "#b5b5b5"};`}
        ></span>
        <span>{scene.activeAction === "drag" ? "Drag" : "Left Click"}</span>
      </span>
      <span class="font-mono text-[#777777]">09:41</span>
    </div>
  </div>

  <!-- Centered Light Minimalist Desktop App Window -->
  <div
    class="absolute overflow-hidden rounded-[8px] border border-[#cccccc] bg-[#ffffff] text-[#2c2c2c] shadow-[0_20px_50px_rgba(0,0,0,0.08)]"
    style="left:76px;top:64px;width:1048px;height:520px;"
  >
    <!-- Window Titlebar -->
    <div
      class="flex h-[48px] items-center justify-between border-b border-[#e5e5e5] bg-[#f8f8f8] px-5"
    >
      <div class="flex items-center gap-3.5">
        <div class="flex items-center gap-2">
          <span class="h-2.5 w-2.5 rounded-full bg-[#cccccc]"></span>
          <span class="h-2.5 w-2.5 rounded-full bg-[#bbbbbb]"></span>
          <span class="h-2.5 w-2.5 rounded-full bg-[#aaaaaa]"></span>
        </div>
        <span class="text-[14px] font-medium tracking-tight text-[#222222]">
          Clickey Workspace
        </span>
        <span
          class="rounded-[3px] border border-[#dcdcdc] bg-[#ffffff] px-2 py-0.5 font-mono text-[10px] text-[#777777]"
        >
          main
        </span>
      </div>

      <div class="flex items-center gap-2.5 font-mono text-[11px]">
        <span
          class="rounded-[3px] border border-[#e0e0e0] bg-[#ffffff] px-2.5 py-1 text-[#666666]"
        >
          15×15 Combo → 3×5 Fine
        </span>
        <span
          class="rounded-[3px] border px-2.5 py-1 font-medium"
          style={scene.task1Done && scene.cardState === "done"
            ? "border-color:#333333;background:#333333;color:#ffffff;"
            : "border-color:#d4d4d4;background:#f2f2f2;color:#444444;"}
        >
          {scene.task1Done && scene.cardState === "done"
            ? "2 / 2 Done"
            : scene.task1Done
              ? "1 / 2 Done"
              : "0 / 2 Done"}
        </span>
      </div>
    </div>

    <!-- Workspace Interior -->
    <div class="relative h-[472px] w-full">
      <!-- Left Pane: Tasks -->
      <div
        class="absolute border-r border-[#e8e8e8] p-6"
        style="left:0;top:0;width:430px;height:472px;"
      >
        <div class="mb-4 flex items-center justify-between">
          <span
            class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#777777]"
          >
            Checklist
          </span>
          <span class="font-mono text-[11px] text-[#999999]">3 items</span>
        </div>

        <div class="space-y-3">
          <!-- Task 1: Center aligns with TASK1_TARGET (265, 199) -->
          <div
            class="flex h-[58px] items-center gap-3.5 rounded-[5px] border px-4"
            style={scene.task1Done
              ? `border-color:${scene.task1Flash > 0.1 ? "#333333" : "#cccccc"};background:${scene.task1Flash > 0.1 ? "#eaeaea" : "#f4f4f4"};`
              : "border-color:#dfdfdf;background:#fafafa;"}
          >
            <div
              class="flex h-5 w-5 shrink-0 items-center justify-center rounded-[3px] border text-[12px] font-bold"
              style={scene.task1Done
                ? "border-color:#2c2c2c;background:#2c2c2c;color:#ffffff;"
                : "border-color:#bbbbbb;background:#ffffff;color:transparent;"}
            >
              ✓
            </div>
            <div class="min-w-0">
              <div
                class="text-[14px] font-medium"
                style={scene.task1Done
                  ? "color:#777777;text-decoration:line-through;"
                  : "color:#222222;"}
              >
                Approve PR #42 — Grid Engine
              </div>
              <div class="font-mono text-[11px] text-[#888888]">
                3 keystrokes · precision left click
              </div>
            </div>
          </div>

          <div
            class="flex h-[58px] items-center gap-3.5 rounded-[5px] border border-[#e6e6e6] bg-[#fcfcfc] px-4"
          >
            <div
              class="h-5 w-5 shrink-0 rounded-[3px] border border-[#cccccc] bg-[#ffffff]"
            ></div>
            <div>
              <div class="text-[14px] font-normal text-[#3c3c3c]">
                Review overlay contrast presets
              </div>
              <div class="font-mono text-[11px] text-[#999999]">
                UI · Appearance
              </div>
            </div>
          </div>

          <div
            class="flex h-[58px] items-center gap-3.5 rounded-[5px] border border-[#e6e6e6] bg-[#fcfcfc] px-4"
          >
            <div
              class="h-5 w-5 shrink-0 rounded-[3px] border border-[#cccccc] bg-[#ffffff]"
            ></div>
            <div>
              <div class="text-[14px] font-normal text-[#3c3c3c]">
                Verify macOS & Wayland builds
              </div>
              <div class="font-mono text-[11px] text-[#999999]">
                CI · Release
              </div>
            </div>
          </div>
        </div>

        <!-- Compact Quiet Spec Card -->
        <div
          class="mt-6 rounded-[5px] border border-[#e5e5e5] bg-[#f7f7f7] px-4 py-3 text-[12px] text-[#666666]"
        >
          <div class="flex items-center justify-between">
            <span class="font-medium text-[#2c2c2c]">Smooth Move</span>
            <span class="font-mono text-[11px] text-[#444444]">220 ms</span>
          </div>
          <div class="mt-1 text-[11px] text-[#888888]">
            Natural curved pointer motion with layered precision.
          </div>
        </div>
      </div>

      <!-- Right Pane: Two-Column Monochrome Kanban Board -->
      <div
        class="absolute grid grid-cols-2 gap-5 p-6"
        style="left:430px;top:0;width:618px;height:472px;"
      >
        <!-- In Progress Column (card center aligns with DRAG_CARD_TARGET 678, 248) -->
        <div
          class="flex flex-col rounded-[6px] border border-[#e4e4e4] bg-[#f6f6f6] p-4"
        >
          <div class="mb-4 flex items-center justify-between">
            <span
              class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#777777]"
            >
              In Progress
            </span>
            <span
              class="rounded-[3px] bg-[#e5e5e5] px-2 py-0.5 font-mono text-[11px] text-[#555555]"
            >
              {scene.cardState === "todo" ? "1" : "0"}
            </span>
          </div>

          {#if scene.cardState === "todo"}
            <div
              class="rounded-[5px] border border-[#c6c6c6] bg-[#ffffff] p-4 shadow-[0_4px_14px_rgba(0,0,0,0.05)]"
            >
              <div class="flex items-center justify-between">
                <span
                  class="rounded-[2px] bg-[#eeeeee] px-2 py-0.5 font-mono text-[10px] font-medium tracking-wider text-[#555555]"
                >
                  DRAG TARGET
                </span>
                <span class="font-mono text-[11px] text-[#999999]">#12</span>
              </div>
              <div class="mt-3 text-[15px] font-medium text-[#222222]">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-[#666666]">
                Two-phase drag without touching the mouse.
              </p>
            </div>
          {:else}
            <div
              class="flex h-[132px] items-center justify-center rounded-[5px] border border-dashed border-[#d0d0d0] font-mono text-[12px] text-[#999999]"
            >
              {scene.cardState === "dragging" ? "Dragging..." : "Moved to Done"}
            </div>
          {/if}
        </div>

        <!-- Done Column (drop center aligns with DONE_DROP_TARGET 965, 252) -->
        <div
          class="flex flex-col rounded-[6px] border p-4"
          style={scene.cardState === "done"
            ? `border-color:${scene.doneFlash > 0.1 ? "#333333" : "#bcbcbc"};background:${scene.doneFlash > 0.1 ? "#eaeaea" : "#f2f2f2"};`
            : "border-style:dashed;border-color:#cccccc;background:#fafafa;"}
        >
          <div class="mb-4 flex items-center justify-between">
            <span
              class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#444444]"
            >
              Done
            </span>
            <span
              class="rounded-[3px] bg-[#e5e5e5] px-2 py-0.5 font-mono text-[11px] text-[#333333]"
            >
              {scene.cardState === "done" ? "1" : "0"}
            </span>
          </div>

          {#if scene.cardState === "done"}
            <div
              class="rounded-[5px] border border-[#999999] bg-[#ffffff] p-4 shadow-[0_6px_18px_rgba(0,0,0,0.06)]"
            >
              <div class="flex items-center justify-between">
                <span
                  class="rounded-[2px] bg-[#2c2c2c] px-2 py-0.5 font-mono text-[10px] font-medium tracking-wider text-[#ffffff]"
                >
                  DONE ✓
                </span>
                <span class="font-mono text-[11px] text-[#777777]">#12</span>
              </div>
              <div class="mt-3 text-[15px] font-medium text-[#222222]">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-[#666666]">
                Dropped cleanly via two-phase drag.
              </p>
            </div>
          {:else}
            <div
              class="flex h-[132px] items-center justify-center rounded-[5px] border border-dashed border-[#d6d6d6] font-mono text-[12px] text-[#888888]"
            >
              Drop Zone
            </div>
          {/if}
        </div>
      </div>
    </div>
  </div>

  <!-- Floating Lifted Card During Active Drag -->
  {#if scene.dragGhostPos}
    <div
      class="pointer-events-none absolute z-20 w-[240px] rounded-[5px] border border-[#777777] bg-[#ffffff] p-3.5 text-[#222222] shadow-[0_22px_46px_rgba(0,0,0,0.18)]"
      style={`left:${scene.dragGhostPos.x}px;top:${scene.dragGhostPos.y}px;transform:translate(-50%,-50%) rotate(1.4deg) scale(1.03);`}
    >
      <div class="flex items-center justify-between">
        <span
          class="font-mono text-[10px] font-medium tracking-wider text-[#666666]"
        >
          DRAGGING
        </span>
        <span class="font-mono text-[10px] text-[#999999]">#12</span>
      </div>
      <div class="mt-1.5 text-[14px] font-medium">Ship v1.2 Release</div>
    </div>
  {/if}

  <!-- Monochrome Click / Drop Ripple Ring -->
  {#if scene.ripple}
    {@const diameter = 12 + easeOutCubic(scene.ripple.progress) * 48}
    <div
      class="pointer-events-none absolute z-25 rounded-full border-2 border-[#262626]"
      style={`left:${scene.ripple.x}px;top:${scene.ripple.y}px;width:${diameter}px;height:${diameter}px;transform:translate(-50%,-50%);opacity:${(1 - scene.ripple.progress) * 0.85};`}
    ></div>
  {/if}

  <!-- Authentic Clickey Canvas Overlay -->
  <div class="pointer-events-none absolute inset-0 z-30">
    <OverlayCanvas
      {config}
      runtime={scene.runtime}
      baseRegion={DEMO_REGION}
      displayRegion={scene.displayRegion}
      activeAction={scene.activeAction}
      dragStartPoint={scene.dragStartPoint}
      actionHintText={scene.actionHintText}
      actionHintOpacity={scene.actionHintOpacity}
      overlayOpacity={scene.overlayOpacity}
      showCenterReticle={true}
      fontScale={1.06}
    />
  </div>

  <!-- Crisp Light-Mode Graphite Pointer -->
  <div
    class="pointer-events-none absolute z-40"
    style={`left:${scene.pointerPos.x}px;top:${scene.pointerPos.y}px;transform:translate(-4px,-2px) scale(${scene.pointerGrabbing ? 0.92 : 1.06});`}
  >
    <svg
      width="26"
      height="26"
      viewBox="0 0 24 24"
      fill="none"
      style="filter:drop-shadow(0 2px 5px rgba(0,0,0,0.28));"
    >
      <path
        d="M4 3L18.5 11.4L11.7 13.1L8.9 19.6L4 3Z"
        fill={scene.pointerGrabbing ? "#555555" : "#1c1c1c"}
        stroke="#ffffff"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
    </svg>
  </div>

  <!-- Floating Light Stationery Keycap HUD -->
  <div
    class="pointer-events-none absolute bottom-[18px] left-1/2 z-50 -translate-x-1/2"
  >
    <div
      class="flex items-center gap-3.5 rounded-[6px] border border-[#c8c8c8] px-4 py-2 text-[#2c2c2c] shadow-[0_10px_28px_rgba(0,0,0,0.12)]"
      style="background:rgba(250,250,250,0.96);"
    >
      <div class="flex items-center gap-2 border-r border-[#dcdcdc] pr-3">
        <span
          class="h-2 w-2 rounded-full"
          style={`background:${scene.runtime ? "#222222" : "#999999"};`}
        ></span>
        <span
          class="whitespace-nowrap font-mono text-[11px] font-medium tracking-wide text-[#444444]"
        >
          {scene.hudPhase}
        </span>
      </div>

      <div class="flex min-w-[155px] items-center justify-center gap-1.5">
        {#if scene.hudKeys.length > 0}
          {#each scene.hudKeys as keyItem, idx (idx)}
            <span
              class="inline-flex h-[25px] min-w-[26px] items-center justify-center rounded-[3px] border px-2 font-mono text-[12px] font-semibold"
              style={keyItem.fresh
                ? "border-color:#262626;background:#262626;color:#ffffff;"
                : "border-color:#cccccc;background:#ffffff;color:#333333;box-shadow:0 1px 0 #d0d0d0;"}
            >
              {keyItem.label}
            </span>
          {/each}
        {:else}
          <span class="font-mono text-[11px] text-[#888888]">
            ⌘ ; to activate
          </span>
        {/if}
      </div>
    </div>
  </div>

  <!-- Seamless Light Paper Loop Reset -->
  {#if scene.resetVeilOpacity > 0.001}
    <div
      class="pointer-events-none absolute inset-0 z-50 bg-[#eaeaea]"
      style={`opacity:${scene.resetVeilOpacity};`}
    ></div>
  {/if}
</div>
