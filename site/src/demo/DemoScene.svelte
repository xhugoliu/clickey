<script lang="ts">
  import { applyKey, createInitialState, regionCenter } from "$lib/core";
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

  // Exact target coordinates matching the fixed 1200x675 light workspace below:
  // 1) Small 20px checkbox on Task 1 -> full 3-key precision (Col -> Row -> 3x5 fine)
  const CHECKBOX1_TARGET: Point = { x: 118, y: 204 };
  // 2) Wide Task 2 row -> Right Click with 2 keys + Space direct
  const TASK2_TARGET: Point = { x: 276, y: 268 };
  // 3) Large draggable card -> Drag Start with 2 keys + Space direct (skip 3x5)
  const DRAG_CARD_TARGET: Point = { x: 678, y: 250 };
  // 4) Huge Done drop column -> Drag End with ONLY 1 column key + Space direct!
  const DONE_COLUMN_TARGET: Point = { x: 995, y: 338 };
  const IDLE_POINTER: Point = { x: 168, y: 552 };

  // Genuine Core Engine plans
  const clickPlan = resolveKeysForPoint(config, DEMO_REGION, CHECKBOX1_TARGET);
  const rightClickPlan = resolveKeysForPoint(
    config,
    DEMO_REGION,
    TASK2_TARGET,
    2,
  );
  const dragStartPlan = resolveKeysForPoint(
    config,
    DEMO_REGION,
    DRAG_CARD_TARGET,
    2,
  );
  // Single column key ('t') + Space direct lands at (1000, 338), dead-center inside Done!
  const dragEndPlan = resolveKeysForPoint(
    config,
    DEMO_REGION,
    DONE_COLUMN_TARGET,
    1,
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
  const rightClickStates = buildStates(rightClickPlan.keys);
  const dragStartStates = buildStates(dragStartPlan.keys);
  const dragEndStates = buildStates(dragEndPlan.keys);
  const dragEndLanding = regionCenter(
    dragEndStates[dragEndStates.length - 1].region,
  );

  function fmtKey(key: string): string {
    if (key === " ") return "Space";
    return key.length === 1 ? key.toUpperCase() : key;
  }

  // 3 complete daily-driver actions in 6.90s (~2.3s per operation)
  const TOTAL_MS = 6900;

  let timeMs = $state(0);

  type DemoWindow = Window & {
    __DEMO_TOTAL_MS__?: number;
    __DEMO_SCHEDULE__?: Array<{ t: number; d: number }>;
    __setDemoTime?: (ms: number) => void;
  };

  function buildFrameSchedule(): Array<{ t: number; d: number }> {
    const segments: Array<{ start: number; end: number; stepMs: number }> = [
      // Scene 1: Precision Left Click on tiny checkbox (3 keys: A -> J -> fine)
      { start: 0, end: 220, stepMs: 0 },
      { start: 220, end: 300, stepMs: 40 },
      { start: 300, end: 520, stepMs: 0 },
      { start: 520, end: 640, stepMs: 40 },
      { start: 640, end: 720, stepMs: 40 },
      { start: 720, end: 880, stepMs: 0 },
      { start: 880, end: 960, stepMs: 40 },
      { start: 960, end: 1180, stepMs: 0 },
      { start: 1180, end: 1660, stepMs: 35 }, // Overlay out + Bezier glide + ripple
      { start: 1660, end: 2040, stepMs: 0 }, // Hold checked Task 1

      // Scene 2: Right-Click Todo -> Context Menu (Enter + W -> M -> Space direct)
      { start: 2040, end: 2120, stepMs: 40 },
      { start: 2120, end: 2220, stepMs: 0 },
      { start: 2220, end: 2300, stepMs: 40 }, // Enter -> Right Click
      { start: 2300, end: 2560, stepMs: 0 },
      { start: 2560, end: 2640, stepMs: 40 }, // Col W
      { start: 2640, end: 2800, stepMs: 0 },
      { start: 2800, end: 2880, stepMs: 40 }, // Row M -> Space direct
      { start: 2880, end: 3020, stepMs: 0 },
      { start: 3020, end: 3500, stepMs: 35 }, // Glide + right-click ripple + context menu pop
      { start: 3500, end: 4160, stepMs: 0 }, // Read context menu on Task 2

      // Scene 3: Two-Phase Drag with Space Direct (C -> M -> Space, then 1-key T -> Space!)
      { start: 4160, end: 4240, stepMs: 40 },
      { start: 4240, end: 4340, stepMs: 0 },
      { start: 4340, end: 4420, stepMs: 40 }, // Enter -> Drag · Start
      { start: 4420, end: 4680, stepMs: 0 },
      { start: 4680, end: 4760, stepMs: 40 }, // Col C
      { start: 4760, end: 4920, stepMs: 0 },
      { start: 4920, end: 5000, stepMs: 40 }, // Row M
      { start: 5000, end: 5140, stepMs: 0 }, // Brief flash -> Space skips 3x5
      { start: 5140, end: 5240, stepMs: 50 }, // Space -> Drag · End + dashed line
      { start: 5240, end: 5540, stepMs: 0 },
      { start: 5540, end: 5620, stepMs: 40 }, // Single Col T -> dashed line snaps into Done!
      { start: 5620, end: 5860, stepMs: 0 }, // Hold 1-key column locked on Done
      { start: 5860, end: 6460, stepMs: 35 }, // Space direct -> glide + grab + drag + drop ripple
      { start: 6460, end: 6780, stepMs: 0 }, // Hold final completed workspace
      { start: 6780, end: 6900, stepMs: 40 }, // Clean loop fade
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
    let contextMenuOpacity = 0;
    let cardState: "todo" | "dragging" | "done" = "todo";
    let dragGhostPos: Point | null = null;
    let doneFlash = 0;

    let hudPhase = "Ready";
    let hudKeys: Array<{ label: string; fresh: boolean }> = [];
    let resetVeilOpacity = 0;

    // =====================================================================
    // Scene 1: Precision Left Click on small checkbox (0 .. 2040ms)
    // =====================================================================
    if (t >= 220 && t < 1250) {
      activeAction = "left";
      if (t < 290) {
        overlayOpacity = easeOutCubic((t - 220) / 70);
      } else if (t >= 1180) {
        overlayOpacity = 1 - easeOutCubic((t - 1180) / 70);
      } else {
        overlayOpacity = 1;
      }

      if (t < 640) {
        runtime = clickStates[0];
        displayRegion = clickStates[0].region;
        hudPhase = "Layer 1 · Col";
        hudKeys = [{ label: "⌘ ;", fresh: t < 340 }];
        actionHintText = "Left Click";
        actionHintOpacity = t < 520 ? 1 : 1 - easeOutCubic((t - 520) / 110);
      } else if (t < 880) {
        runtime = clickStates[1];
        const p = clamp((t - 640) / 80, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[0].region,
          clickStates[1].region,
          p,
        );
        hudPhase = "Layer 1 · Row";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: t < 760 },
        ];
      } else if (t < 1180) {
        runtime = clickStates[2];
        const p = clamp((t - 880) / 80, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[1].region,
          clickStates[2].region,
          p,
        );
        hudPhase = "Layer 2 · 3×5";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: false },
          { label: fmtKey(clickPlan.keys[1]), fresh: t < 1000 },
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

    if (t >= 1200 && t < 2040) {
      const moveP = clamp((t - 1200) / 210, 0, 1);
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
        { label: fmtKey(clickPlan.keys[2] ?? "Space"), fresh: t < 1340 },
      ];
    }
    if (t >= 1410 && t < 1650) {
      ripple = {
        x: clickPlan.landingPoint.x,
        y: clickPlan.landingPoint.y,
        progress: clamp((t - 1410) / 240, 0, 1),
      };
    }
    if (t >= 1410 && t < 6850) {
      task1Done = true;
      task1Flash = clamp(1 - (t - 1410) / 240, 0, 1);
    }

    if (t >= 2040 && t < 3040) {
      pointerPos = clickPlan.landingPoint;
    }

    // =====================================================================
    // Scene 2: Right-Click Todo -> Context Menu (2040 .. 4160ms)
    // =====================================================================
    if (t >= 2040 && t < 3090) {
      if (t < 2110) {
        overlayOpacity = easeOutCubic((t - 2040) / 70);
      } else if (t >= 3020) {
        overlayOpacity = 1 - easeOutCubic((t - 3020) / 70);
      } else {
        overlayOpacity = 1;
      }

      if (t < 2220) {
        activeAction = "left";
        runtime = rightClickStates[0];
        displayRegion = rightClickStates[0].region;
        actionHintText = "Left Click";
        actionHintOpacity = 1;
        hudPhase = "Activate";
        hudKeys = [{ label: "⌘ ;", fresh: t < 2140 }];
      } else if (t < 2560) {
        activeAction = "right";
        runtime = rightClickStates[0];
        displayRegion = rightClickStates[0].region;
        actionHintText = "Right Click";
        actionHintOpacity = t < 2460 ? 1 : 1 - easeOutCubic((t - 2460) / 100);
        hudPhase = "Mode · Right";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: "Enter", fresh: t < 2340 },
        ];
      } else if (t < 2800) {
        activeAction = "right";
        runtime = rightClickStates[1];
        const p = clamp((t - 2560) / 80, 0, 1);
        displayRegion = interpolateRegion(
          rightClickStates[0].region,
          rightClickStates[1].region,
          p,
        );
        hudPhase = "Right · Col";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(rightClickPlan.keys[0]), fresh: t < 2680 },
        ];
      } else if (t < 3020) {
        activeAction = "right";
        runtime = rightClickStates[2];
        const p = clamp((t - 2800) / 80, 0, 1);
        displayRegion = interpolateRegion(
          rightClickStates[1].region,
          rightClickStates[2].region,
          p,
        );
        hudPhase = "Space · Direct";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(rightClickPlan.keys[0]), fresh: false },
          { label: fmtKey(rightClickPlan.keys[1]), fresh: t < 2920 },
        ];
      } else {
        activeAction = "right";
        runtime = rightClickStates[2];
        displayRegion = rightClickStates[2].region;
        hudPhase = "Right Click";
        hudKeys = [
          { label: fmtKey(rightClickPlan.keys[0]), fresh: false },
          { label: fmtKey(rightClickPlan.keys[1]), fresh: false },
          { label: "Space", fresh: true },
        ];
      }
    }

    if (t >= 3040 && t < 4160) {
      activeAction = "right";
      const moveP = clamp((t - 3040) / 190, 0, 1);
      pointerPos = sampleCurvedPath(
        clickPlan.landingPoint,
        rightClickPlan.landingPoint,
        moveP,
        { curveSpread: 0.1, bendSign: 1 },
      );
      hudPhase = "Context Menu";
      hudKeys = [
        { label: fmtKey(rightClickPlan.keys[0]), fresh: false },
        { label: fmtKey(rightClickPlan.keys[1]), fresh: false },
        { label: "Space", fresh: t < 3180 },
      ];
    }
    if (t >= 3230 && t < 3470) {
      ripple = {
        x: rightClickPlan.landingPoint.x,
        y: rightClickPlan.landingPoint.y,
        progress: clamp((t - 3230) / 240, 0, 1),
      };
    }
    if (t >= 3230 && t < 4160) {
      contextMenuOpacity = clamp((t - 3230) / 110, 0, 1);
    }

    if (t >= 4160 && t < 5880) {
      pointerPos = rightClickPlan.landingPoint;
    }

    // =====================================================================
    // Scene 3: Two-Phase Drag with Space Direct (4160 .. 6900ms)
    //   Start: C -> M -> Space (large card skips 3x5)
    //   End:   T -> Space (1-key column direct into huge Done drop zone!)
    // =====================================================================
    if (t >= 4160 && t < 5930) {
      if (t < 4230) {
        overlayOpacity = easeOutCubic((t - 4160) / 70);
      } else if (t >= 5860) {
        overlayOpacity = 1 - easeOutCubic((t - 5860) / 70);
      } else {
        overlayOpacity = 1;
      }

      if (t < 4340) {
        activeAction = "left";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Left Click";
        actionHintOpacity = 1;
        hudPhase = "Activate";
        hudKeys = [{ label: "⌘ ;", fresh: t < 4260 }];
      } else if (t < 4680) {
        activeAction = "drag";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Drag · Start";
        actionHintOpacity = t < 4580 ? 1 : 1 - easeOutCubic((t - 4580) / 100);
        hudPhase = "Mode · Drag";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: "Enter", fresh: t < 4460 },
        ];
      } else if (t < 4920) {
        activeAction = "drag";
        runtime = dragStartStates[1];
        const p = clamp((t - 4680) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[0].region,
          dragStartStates[1].region,
          p,
        );
        hudPhase = "Drag Start · Col";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(dragStartPlan.keys[0]), fresh: t < 4800 },
        ];
      } else if (t < 5140) {
        activeAction = "drag";
        runtime = dragStartStates[2];
        const p = clamp((t - 4920) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[1].region,
          dragStartStates[2].region,
          p,
        );
        hudPhase = "Card · Space Direct";
        hudKeys = [
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: t < 5040 },
        ];
      } else if (t < 5540) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[0];
        const p = clamp((t - 5140) / 90, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[2].region,
          dragEndStates[0].region,
          p,
        );
        actionHintText = "Drag · End";
        actionHintOpacity = t < 5440 ? 1 : 1 - easeOutCubic((t - 5440) / 100);
        hudPhase = "Drag · Phase 2";
        hudKeys = [
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: false },
          { label: "Space", fresh: t < 5280 },
        ];
      } else if (t < 5860) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[1];
        const p = clamp((t - 5540) / 80, 0, 1);
        displayRegion = interpolateRegion(
          dragEndStates[0].region,
          dragEndStates[1].region,
          p,
        );
        hudPhase = "1-Key · Space Direct";
        hudKeys = [
          { label: "Space", fresh: false },
          { label: fmtKey(dragEndPlan.keys[0]), fresh: t < 5660 },
        ];
      } else {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[1];
        displayRegion = dragEndStates[1].region;
        hudPhase = "Drop · Direct";
        hudKeys = [
          { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
          { label: "Space", fresh: true },
        ];
      }
    }

    if (t >= 5880 && t < 6020) {
      activeAction = "drag";
      const p = clamp((t - 5880) / 140, 0, 1);
      pointerPos = sampleCurvedPath(
        rightClickPlan.landingPoint,
        dragStartPlan.landingPoint,
        p,
        { curveSpread: 0.08, bendSign: -1 },
      );
      hudPhase = "Dragging";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: "Space", fresh: t < 5980 },
      ];
    } else if (t >= 6020 && t < 6260) {
      activeAction = "drag";
      const p = clamp((t - 6020) / 240, 0, 1);
      pointerPos = sampleCurvedPath(
        dragStartPlan.landingPoint,
        dragEndLanding,
        p,
        { curveSpread: 0.12, bendSign: -1 },
      );
      pointerGrabbing = true;
      cardState = "dragging";
      dragGhostPos = pointerPos;
      hudPhase = "Dragging";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: "Space", fresh: false },
      ];
    } else if (t >= 6260) {
      activeAction = "drag";
      pointerPos = dragEndLanding;
      cardState = "done";
      doneFlash = clamp(1 - (t - 6260) / 240, 0, 1);
      hudPhase = "Dropped in Done";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: "Space", fresh: false },
      ];
      if (t < 6460) {
        ripple = {
          x: dragEndLanding.x,
          y: dragEndLanding.y,
          progress: clamp((t - 6260) / 200, 0, 1),
        };
      }
    }

    if (t >= 6780) {
      resetVeilOpacity = easeInOutCubic((t - 6780) / 120) * 0.78;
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
      contextMenuOpacity,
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
    style="background-image:linear-gradient(to right, rgba(0,0,0,0.034) 1px, transparent 1px), linear-gradient(to bottom, rgba(0,0,0,0.034) 1px, transparent 1px);background-size:48px 48px;"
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
    <div class="flex items-center gap-3.5 font-mono text-[11px] text-[#666666]">
      <span class="inline-flex items-center gap-1.5 text-[#333333]">
        <span
          class="h-1.5 w-1.5 rounded-full"
          style={`background:${scene.runtime ? "#222222" : "#b5b5b5"};`}
        ></span>
        <span>
          {scene.activeAction === "drag"
            ? "Drag"
            : scene.activeAction === "right"
              ? "Right Click"
              : "Left Click"}
        </span>
      </span>
      <span class="text-[#777777]">09:41</span>
    </div>
  </div>

  <!-- Centered Light Minimalist Desktop App Window (clean hairlines, minimal nesting) -->
  <div
    class="absolute overflow-hidden rounded-[8px] border border-[#cccccc] bg-[#ffffff] text-[#2c2c2c] shadow-[0_18px_46px_rgba(0,0,0,0.08)]"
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
        <span class="font-mono text-[11px] text-[#888888]">main</span>
      </div>

      <div class="flex items-center gap-4 font-mono text-[11px] text-[#666666]">
        <span>15×15 Combo → 3×5 Fine</span>
        <span
          class="rounded-[3px] px-2 py-0.5 font-medium"
          style={scene.task1Done && scene.cardState === "done"
            ? "background:#2c2c2c;color:#ffffff;"
            : "background:#efefef;color:#444444;"}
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
      <!-- Left Pane: Hairline-Divided Checklist -->
      <div
        class="absolute border-r border-[#eaeaea] px-6 py-5"
        style="left:0;top:0;width:430px;height:472px;"
      >
        <div
          class="mb-2 flex items-center justify-between border-b border-[#ececec] pb-2.5"
        >
          <span
            class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#777777]"
          >
            Checklist
          </span>
          <span class="font-mono text-[11px] text-[#999999]">3 items</span>
        </div>

        <div class="divide-y divide-[#efefef]">
          <!-- Task 1: Small checkbox at (118, 204) -->
          <div
            class="flex h-[64px] items-center gap-3.5 px-2"
            style={scene.task1Flash > 0.1 ? "background:#efefef;" : ""}
          >
            <div
              class="flex h-5 w-5 shrink-0 items-center justify-center rounded-[3px] border text-[12px] font-bold"
              style={scene.task1Done
                ? "border-color:#2c2c2c;background:#2c2c2c;color:#ffffff;"
                : "border-color:#b5b5b5;background:#ffffff;color:transparent;"}
            >
              ✓
            </div>
            <div class="min-w-0">
              <div
                class="text-[14px] font-medium"
                style={scene.task1Done
                  ? "color:#888888;text-decoration:line-through;"
                  : "color:#222222;"}
              >
                Approve PR #42 — Grid Engine
              </div>
              <div class="font-mono text-[11px] text-[#888888]">
                3 keys · precision checkbox click
              </div>
            </div>
          </div>

          <!-- Task 2: Center at (276, 268) for Right-Click context menu -->
          <div
            class="flex h-[64px] items-center gap-3.5 px-2"
            style={scene.contextMenuOpacity > 0.05 ? "background:#f4f4f4;" : ""}
          >
            <div
              class="h-5 w-5 shrink-0 rounded-[3px] border border-[#cccccc] bg-[#ffffff]"
            ></div>
            <div>
              <div class="text-[14px] font-medium text-[#2c2c2c]">
                Review overlay contrast presets
              </div>
              <div class="font-mono text-[11px] text-[#888888]">
                right click · context menu
              </div>
            </div>
          </div>

          <!-- Task 3 -->
          <div class="flex h-[64px] items-center gap-3.5 px-2">
            <div
              class="h-5 w-5 shrink-0 rounded-[3px] border border-[#cccccc] bg-[#ffffff]"
            ></div>
            <div>
              <div class="text-[14px] font-normal text-[#444444]">
                Verify macOS & Wayland builds
              </div>
              <div class="font-mono text-[11px] text-[#999999]">
                CI · Release
              </div>
            </div>
          </div>
        </div>

        <!-- Quiet Footer Metadata -->
        <div
          class="mt-10 flex items-center justify-between border-t border-[#efefef] pt-4 font-mono text-[11px] text-[#888888]"
        >
          <span>Smooth Move · 220 ms</span>
          <span>Space = Direct</span>
        </div>
      </div>

      <!-- Right Pane: Two-Column Clean Kanban Board (zero double-nested boxes) -->
      <div
        class="absolute grid grid-cols-2 gap-6 px-6 py-5"
        style="left:430px;top:0;width:618px;height:472px;"
      >
        <!-- In Progress Column -->
        <div class="flex flex-col">
          <div
            class="mb-4 flex items-center justify-between border-b border-[#ececec] pb-2.5"
          >
            <span
              class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#777777]"
            >
              In Progress
            </span>
            <span class="font-mono text-[11px] text-[#888888]">
              {scene.cardState === "todo" ? "1" : "0"}
            </span>
          </div>

          {#if scene.cardState === "todo"}
            <div
              class="rounded-[5px] border border-[#c6c6c6] bg-[#fafafa] p-4 shadow-[0_3px_10px_rgba(0,0,0,0.04)]"
            >
              <div
                class="flex items-center justify-between font-mono text-[10px] text-[#777777]"
              >
                <span>DRAG · SPACE DIRECT</span>
                <span>#12</span>
              </div>
              <div class="mt-2.5 text-[15px] font-medium text-[#222222]">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-[#666666]">
                Large target — skip 3×5 with Space.
              </p>
            </div>
          {:else}
            <div
              class="flex h-[132px] items-center justify-center font-mono text-[12px] text-[#b0b0b0]"
            >
              {scene.cardState === "dragging" ? "Dragging..." : "—"}
            </div>
          {/if}
        </div>

        <!-- Done Column (single clean dashed drop area, center around y=338 for 1-key T + Space!) -->
        <div class="flex flex-col">
          <div
            class="mb-4 flex items-center justify-between border-b border-[#ececec] pb-2.5"
          >
            <span
              class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-[#444444]"
            >
              Done
            </span>
            <span class="font-mono text-[11px] text-[#555555]">
              {scene.cardState === "done" ? "1" : "0"}
            </span>
          </div>

          <div
            class="flex flex-1 flex-col rounded-[5px] border p-4"
            style={scene.cardState === "done"
              ? `border-color:${scene.doneFlash > 0.1 ? "#2c2c2c" : "#b8b8b8"};background:${scene.doneFlash > 0.1 ? "#ececec" : "#f7f7f7"};`
              : "border-style:dashed;border-color:#cccccc;background:#fcfcfc;align-items:center;justify-content:center;"}
          >
            {#if scene.cardState === "done"}
              <div
                class="flex items-center justify-between font-mono text-[10px] text-[#555555]"
              >
                <span class="font-semibold text-[#222222]">DONE ✓</span>
                <span>#12</span>
              </div>
              <div class="mt-2.5 text-[15px] font-medium text-[#222222]">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-[#666666]">
                Dropped via 1-key T + Space.
              </p>
            {:else}
              <span class="font-mono text-[12px] text-[#888888]">
                Drop Zone
              </span>
            {/if}
          </div>
        </div>
      </div>
    </div>
  </div>

  <!-- Right-Click Context Menu Popup on Task 2 -->
  {#if scene.contextMenuOpacity > 0.01}
    <div
      class="pointer-events-none absolute z-20 w-[184px] overflow-hidden rounded-[5px] border border-[#c6c6c6] bg-[#ffffff] p-1 text-[12px] text-[#2c2c2c] shadow-[0_14px_34px_rgba(0,0,0,0.14)]"
      style={`left:${rightClickPlan.landingPoint.x + 8}px;top:${rightClickPlan.landingPoint.y + 6}px;opacity:${scene.contextMenuOpacity};transform:scale(${0.96 + scene.contextMenuOpacity * 0.04});transform-origin:top left;`}
    >
      <div
        class="flex items-center justify-between rounded-[3px] bg-[#efefef] px-2.5 py-1.5 font-medium text-[#222222]"
      >
        <span>Pin to top</span>
        <span class="font-mono text-[10px] text-[#666666]">★</span>
      </div>
      <div
        class="flex items-center justify-between px-2.5 py-1.5 text-[#444444]"
      >
        <span>Mark done</span>
        <span class="font-mono text-[10px] text-[#888888]">✓</span>
      </div>
      <div class="my-1 border-t border-[#eaeaea]"></div>
      <div
        class="flex items-center justify-between px-2.5 py-1.5 text-[#888888]"
      >
        <span>Archive</span>
        <span class="font-mono text-[10px]">⌫</span>
      </div>
    </div>
  {/if}

  <!-- Floating Lifted Card During Active Drag -->
  {#if scene.dragGhostPos}
    <div
      class="pointer-events-none absolute z-20 w-[240px] rounded-[5px] border border-[#777777] bg-[#ffffff] p-3.5 text-[#222222] shadow-[0_22px_46px_rgba(0,0,0,0.18)]"
      style={`left:${scene.dragGhostPos.x}px;top:${scene.dragGhostPos.y}px;transform:translate(-50%,-50%) rotate(1.4deg) scale(1.03);`}
    >
      <div
        class="flex items-center justify-between font-mono text-[10px] text-[#666666]"
      >
        <span>DRAGGING</span>
        <span>#12</span>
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
      class="flex items-center gap-3.5 rounded-[5px] border border-[#c8c8c8] px-4 py-2 text-[#2c2c2c] shadow-[0_10px_28px_rgba(0,0,0,0.12)]"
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
