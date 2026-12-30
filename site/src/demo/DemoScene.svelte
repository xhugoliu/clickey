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

  // Exact target coordinates matching the fixed 1200x675 mock workspace below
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

  // Timeline constants (ms) — total 10800ms seamless loop
  const TOTAL_MS = 10800;

  let timeMs = $state(0);

  // Expose deterministic frame driver for headless Chrome CDP capture
  type DemoWindow = Window & {
    __DEMO_TOTAL_MS__?: number;
    __DEMO_SCHEDULE__?: Array<{ t: number; d: number }>;
    __setDemoTime?: (ms: number) => void;
  };

  function buildFrameSchedule(): Array<{ t: number; d: number }> {
    // Variable frame rate: crisp 24fps during pointer/drag motion, 20fps during
    // grid crops/fades, and single held frames during reading pauses.
    const segments: Array<{ start: number; end: number; stepMs: number }> = [
      { start: 0, end: 520, stepMs: 0 }, // Idle hold
      { start: 520, end: 720, stepMs: 50 }, // Overlay fade-in + keycap pop
      { start: 720, end: 1220, stepMs: 0 }, // Read 15x15 grid + Left Click pill
      { start: 1220, end: 1440, stepMs: 55 }, // Action pill fade-out
      { start: 1440, end: 1620, stepMs: 45 }, // Col crop animation
      { start: 1620, end: 2120, stepMs: 0 }, // Hold column strip
      { start: 2120, end: 2300, stepMs: 45 }, // Row crop -> Layer 2 3x5
      { start: 2300, end: 2920, stepMs: 0 }, // Hold Layer 2 over Task 1
      { start: 2920, end: 3880, stepMs: 40 }, // Overlay out + Bezier glide + ripple + check
      { start: 3880, end: 4520, stepMs: 0 }, // Hold checked task
      { start: 4520, end: 4720, stepMs: 50 }, // Overlay fade-in for Scene 2
      { start: 4720, end: 4960, stepMs: 0 }, // Brief hold before Enter
      { start: 4960, end: 5160, stepMs: 50 }, // Enter -> Drag · Start badge
      { start: 5160, end: 5620, stepMs: 0 }, // Read Drag · Start
      { start: 5620, end: 5800, stepMs: 45 }, // Drag Start col crop
      { start: 5800, end: 6260, stepMs: 0 }, // Hold col strip
      { start: 6260, end: 6440, stepMs: 45 }, // Drag Start row crop
      { start: 6440, end: 6920, stepMs: 0 }, // Hold over card
      { start: 6920, end: 7160, stepMs: 60 }, // Space -> Drag · End reset + dashed line
      { start: 7160, end: 7680, stepMs: 0 }, // Read Drag · End + dashed preview
      { start: 7680, end: 7860, stepMs: 45 }, // Drag End col crop (dashed line moves!)
      { start: 7860, end: 8280, stepMs: 0 }, // Hold col strip
      { start: 8280, end: 8460, stepMs: 45 }, // Drag End row crop onto Done zone
      { start: 8460, end: 8880, stepMs: 0 }, // Hold locked onto Done zone
      { start: 8880, end: 10040, stepMs: 40 }, // Overlay out + glide + grab + drag + drop ripple
      { start: 10040, end: 10620, stepMs: 0 }, // Hold completed board
      { start: 10620, end: 10800, stepMs: 60 }, // Smooth loop reset fade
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

  // Pure derived snapshot of the entire scene at `timeMs`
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
    let ripple: {
      x: number;
      y: number;
      progress: number;
      color: string;
    } | null = null;

    let task1Done = false;
    let task1Flash = 0;
    let cardState: "todo" | "dragging" | "done" = "todo";
    let dragGhostPos: Point | null = null;
    let doneFlash = 0;

    let hudPhase = "Ready";
    let hudKeys: Array<{ label: string; fresh: boolean }> = [];
    let resetVeilOpacity = 0;

    // --- Scene 1: Precision Left Click (0 .. 4520ms) ---
    if (t >= 520 && t < 3060) {
      activeAction = "left";
      if (t < 720) {
        overlayOpacity = easeOutCubic((t - 520) / 200);
      } else if (t >= 2920) {
        overlayOpacity = 1 - easeOutCubic((t - 2920) / 140);
      } else {
        overlayOpacity = 1;
      }

      if (t < 1440) {
        runtime = clickStates[0];
        displayRegion = clickStates[0].region;
        hudPhase = "Layer 1 · Column";
        hudKeys = [{ label: "⌘ ;", fresh: t < 740 }];
        actionHintText = "Left Click";
        if (t < 1220) {
          actionHintOpacity = 1;
        } else {
          actionHintOpacity = 1 - easeOutCubic((t - 1220) / 200);
        }
      } else if (t < 2120) {
        runtime = clickStates[1];
        const p = clamp((t - 1440) / 160, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[0].region,
          clickStates[1].region,
          p,
        );
        hudPhase = "Layer 1 · Row";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: t < 1640 },
        ];
      } else if (t < 2920) {
        runtime = clickStates[2];
        const p = clamp((t - 2120) / 170, 0, 1);
        displayRegion = interpolateRegion(
          clickStates[1].region,
          clickStates[2].region,
          p,
        );
        hudPhase = "Layer 2 · Fine 3×5";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: fmtKey(clickPlan.keys[0]), fresh: false },
          { label: fmtKey(clickPlan.keys[1]), fresh: t < 2340 },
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

    // Scene 1 pointer movement & click feedback
    if (t >= 2980 && t < 4520) {
      const moveP = clamp((t - 2980) / 460, 0, 1);
      pointerPos = sampleCurvedPath(
        IDLE_POINTER,
        clickPlan.landingPoint,
        moveP,
        { curveSpread: 0.12, bendSign: -1 },
      );
      hudPhase = "Left Click";
      hudKeys = [
        { label: "⌘ ;", fresh: false },
        { label: fmtKey(clickPlan.keys[0]), fresh: false },
        { label: fmtKey(clickPlan.keys[1]), fresh: false },
        { label: fmtKey(clickPlan.keys[2] ?? "Space"), fresh: t < 3220 },
      ];
    }
    if (t >= 3440 && t < 3860) {
      ripple = {
        x: clickPlan.landingPoint.x,
        y: clickPlan.landingPoint.y,
        progress: clamp((t - 3440) / 420, 0, 1),
        color: "#34d399",
      };
    }
    if (t >= 3440 && t < 10720) {
      task1Done = true;
      task1Flash = clamp(1 - (t - 3440) / 460, 0, 1);
    }

    // Keep pointer at Task 1 until Scene 2 execution starts
    if (t >= 4520 && t < 8940) {
      pointerPos = clickPlan.landingPoint;
    }

    // --- Scene 2: Two-Phase Drag (4520 .. 10800ms) ---
    if (t >= 4520 && t < 9020) {
      if (t < 4720) {
        overlayOpacity = easeOutCubic((t - 4520) / 200);
      } else if (t >= 8880) {
        overlayOpacity = 1 - easeOutCubic((t - 8880) / 140);
      } else {
        overlayOpacity = 1;
      }

      if (t < 4960) {
        activeAction = "left";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Left Click";
        actionHintOpacity = 1;
        hudPhase = "Activate";
        hudKeys = [{ label: "⌘ ;", fresh: t < 4740 }];
      } else if (t < 5620) {
        activeAction = "drag";
        runtime = dragStartStates[0];
        displayRegion = dragStartStates[0].region;
        actionHintText = "Drag · Start";
        actionHintOpacity = t < 5460 ? 1 : 1 - easeOutCubic((t - 5460) / 160);
        hudPhase = "Switch → Drag";
        hudKeys = [
          { label: "⌘ ;", fresh: false },
          { label: "Enter", fresh: t < 5180 },
        ];
      } else if (t < 6260) {
        activeAction = "drag";
        runtime = dragStartStates[1];
        const p = clamp((t - 5620) / 160, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[0].region,
          dragStartStates[1].region,
          p,
        );
        hudPhase = "Drag Start · Col";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(dragStartPlan.keys[0]), fresh: t < 5840 },
        ];
      } else if (t < 6920) {
        activeAction = "drag";
        runtime = dragStartStates[2];
        const p = clamp((t - 6260) / 160, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[1].region,
          dragStartStates[2].region,
          p,
        );
        hudPhase = "Drag Start · Direct";
        hudKeys = [
          { label: "Enter", fresh: false },
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: t < 6470 },
        ];
      } else if (t < 7680) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[0];
        const p = clamp((t - 6920) / 170, 0, 1);
        displayRegion = interpolateRegion(
          dragStartStates[2].region,
          dragEndStates[0].region,
          p,
        );
        actionHintText = "Drag · End";
        actionHintOpacity = t < 7520 ? 1 : 1 - easeOutCubic((t - 7520) / 160);
        hudPhase = "Drag · Phase 2";
        hudKeys = [
          { label: fmtKey(dragStartPlan.keys[0]), fresh: false },
          { label: fmtKey(dragStartPlan.keys[1]), fresh: false },
          { label: "Space", fresh: t < 7160 },
        ];
      } else if (t < 8280) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[1];
        const p = clamp((t - 7680) / 160, 0, 1);
        displayRegion = interpolateRegion(
          dragEndStates[0].region,
          dragEndStates[1].region,
          p,
        );
        hudPhase = "Drag End · Col";
        hudKeys = [
          { label: "Space", fresh: false },
          { label: fmtKey(dragEndPlan.keys[0]), fresh: t < 7900 },
        ];
      } else if (t < 8880) {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[2];
        const p = clamp((t - 8280) / 160, 0, 1);
        displayRegion = interpolateRegion(
          dragEndStates[1].region,
          dragEndStates[2].region,
          p,
        );
        hudPhase = "Drag End · Row";
        hudKeys = [
          { label: "Space", fresh: false },
          { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
          { label: fmtKey(dragEndPlan.keys[1]), fresh: t < 8500 },
        ];
      } else {
        activeAction = "drag";
        dragStartPoint = dragStartPlan.landingPoint;
        runtime = dragEndStates[2];
        displayRegion = dragEndStates[2].region;
        hudPhase = "Execute Drag";
        hudKeys = [
          { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
          { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
          { label: "Space", fresh: true },
        ];
      }
    }

    // Scene 2 pointer glide to card -> grab -> drag to Done -> drop
    if (t >= 8940 && t < 9220) {
      activeAction = "drag";
      const p = clamp((t - 8940) / 280, 0, 1);
      pointerPos = sampleCurvedPath(
        clickPlan.landingPoint,
        dragStartPlan.landingPoint,
        p,
        { curveSpread: 0.08, bendSign: -1 },
      );
      hudPhase = "Dragging Card";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: t < 9120 },
      ];
    } else if (t >= 9220 && t < 9680) {
      activeAction = "drag";
      const p = clamp((t - 9220) / 460, 0, 1);
      pointerPos = sampleCurvedPath(
        dragStartPlan.landingPoint,
        dragEndPlan.landingPoint,
        p,
        { curveSpread: 0.14, bendSign: -1 },
      );
      pointerGrabbing = true;
      cardState = "dragging";
      dragGhostPos = pointerPos;
      hudPhase = "Dragging Card";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: false },
      ];
    } else if (t >= 9680) {
      activeAction = "drag";
      pointerPos = dragEndPlan.landingPoint;
      cardState = "done";
      doneFlash = clamp(1 - (t - 9680) / 440, 0, 1);
      hudPhase = "Dropped in Done";
      hudKeys = [
        { label: fmtKey(dragEndPlan.keys[0]), fresh: false },
        { label: fmtKey(dragEndPlan.keys[1]), fresh: false },
        { label: "Space", fresh: false },
      ];
      if (t < 10040) {
        ripple = {
          x: dragEndPlan.landingPoint.x,
          y: dragEndPlan.landingPoint.y,
          progress: clamp((t - 9680) / 360, 0, 1),
          color: "#34d399",
        };
      }
    }

    // Subtle loop fade back to clean start
    if (t >= 10620) {
      const p = easeInOutCubic((t - 10620) / 180);
      resetVeilOpacity = p * 0.65;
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
  class="relative overflow-hidden select-none"
  style="width:1200px;height:675px;background:radial-gradient(circle at 18% 16%, #2b344d 0%, #161926 48%, #0d0f17 100%);font-family:-apple-system,BlinkMacSystemFont,'SF Pro Display','Inter','Segoe UI',sans-serif;"
>
  <!-- Ambient Wallpaper Glows -->
  <div
    class="pointer-events-none absolute -top-28 -right-24 h-80 w-80 rounded-full opacity-30 blur-3xl"
    style="background:radial-gradient(circle, #60a5fa, transparent 70%);"
  ></div>
  <div
    class="pointer-events-none absolute -bottom-28 -left-20 h-80 w-80 rounded-full opacity-25 blur-3xl"
    style="background:radial-gradient(circle, #818cf8, transparent 70%);"
  ></div>

  <!-- Top System Menu Bar -->
  <div
    class="flex h-[34px] items-center justify-between border-b border-white/10 bg-black/40 px-5 text-[12px] font-medium text-white/85"
  >
    <div class="flex items-center gap-4">
      <div class="flex items-center gap-2 font-bold text-white">
        <span
          class="inline-flex h-4 w-4 items-center justify-center rounded bg-white/90 text-[10px] font-black text-zinc-950"
        >
          #
        </span>
        <span>Clickey</span>
      </div>
      <span class="text-white/50">File</span>
      <span class="text-white/50">Edit</span>
      <span class="text-white/50">Workspace</span>
    </div>
    <div class="flex items-center gap-3 text-[11px] text-white/70">
      <span
        class="inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-white/10 px-2.5 py-0.5 font-medium text-white/90"
      >
        <span
          class="h-1.5 w-1.5 rounded-full"
          style={`background:${scene.runtime ? "#34d399" : "#a1a1aa"};`}
        ></span>
        <span>{scene.activeAction === "drag" ? "Drag" : "Left Click"}</span>
      </span>
      <span class="font-mono">09:41</span>
    </div>
  </div>

  <!-- Centered Desktop App Window (fixed geometry so targets are pixel-exact) -->
  <div
    class="absolute overflow-hidden rounded-2xl border border-white/15 text-zinc-100 shadow-[0_28px_72px_rgba(0,0,0,0.62)]"
    style="left:76px;top:64px;width:1048px;height:520px;background:rgba(20,23,34,0.94);"
  >
    <!-- Window Titlebar -->
    <div
      class="flex h-[48px] items-center justify-between border-b border-white/10 bg-white/[0.03] px-5"
    >
      <div class="flex items-center gap-3.5">
        <div class="flex items-center gap-2">
          <span class="h-3 w-3 rounded-full bg-rose-400/90"></span>
          <span class="h-3 w-3 rounded-full bg-amber-400/90"></span>
          <span class="h-3 w-3 rounded-full bg-emerald-400/90"></span>
        </div>
        <span class="text-[14px] font-semibold tracking-tight text-white">
          Clickey Workspace
        </span>
        <span
          class="rounded-md border border-white/10 bg-white/[0.05] px-2 py-0.5 text-[11px] font-medium text-zinc-300"
        >
          main
        </span>
      </div>

      <div class="flex items-center gap-2.5 text-[12px]">
        <span
          class="rounded-lg border border-white/10 bg-white/[0.04] px-3 py-1 text-zinc-300"
        >
          15×15 Combo → 3×5 Fine
        </span>
        <span
          class="rounded-lg border border-emerald-400/30 bg-emerald-500/15 px-2.5 py-1 font-semibold text-emerald-300"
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
        class="absolute border-r border-white/10 p-6"
        style="left:0;top:0;width:430px;height:472px;"
      >
        <div class="mb-4 flex items-center justify-between">
          <span
            class="text-[12px] font-semibold uppercase tracking-wider text-zinc-400"
          >
            Checklist
          </span>
          <span class="font-mono text-[11px] text-zinc-500">3 items</span>
        </div>

        <div class="space-y-3">
          <!-- Task 1: Exact center aligns with TASK1_TARGET (298, 248) -->
          <div
            class="flex h-[58px] items-center gap-3.5 rounded-xl border px-4"
            style={scene.task1Done
              ? `border-color:rgba(52,211,153,${0.45 + scene.task1Flash * 0.45});background:rgba(16,185,129,${0.14 + scene.task1Flash * 0.14});box-shadow:0 0 ${Math.round(scene.task1Flash * 24)}px rgba(52,211,153,0.35);`
              : "border-color:rgba(255,255,255,0.12);background:rgba(255,255,255,0.045);"}
          >
            <div
              class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md border text-[12px] font-bold"
              style={scene.task1Done
                ? "border-color:#34d399;background:#34d399;color:#09090b;"
                : "border-color:#71717a;color:transparent;"}
            >
              ✓
            </div>
            <div class="min-w-0">
              <div
                class="text-[14px] font-semibold"
                style={scene.task1Done
                  ? "color:#a7f3d0;text-decoration:line-through;"
                  : "color:#fafafa;"}
              >
                Approve PR #42 — Grid Engine
              </div>
              <div class="text-[11px] text-zinc-400">
                3 keystrokes · precision left click
              </div>
            </div>
          </div>

          <div
            class="flex h-[58px] items-center gap-3.5 rounded-xl border border-white/10 bg-white/[0.03] px-4"
          >
            <div
              class="h-5 w-5 shrink-0 rounded-md border border-zinc-600"
            ></div>
            <div>
              <div class="text-[14px] font-medium text-zinc-200">
                Review overlay contrast presets
              </div>
              <div class="text-[11px] text-zinc-500">UI · Appearance</div>
            </div>
          </div>

          <div
            class="flex h-[58px] items-center gap-3.5 rounded-xl border border-white/10 bg-white/[0.03] px-4"
          >
            <div
              class="h-5 w-5 shrink-0 rounded-md border border-zinc-600"
            ></div>
            <div>
              <div class="text-[14px] font-medium text-zinc-200">
                Verify macOS & Wayland builds
              </div>
              <div class="text-[11px] text-zinc-500">CI · Release</div>
            </div>
          </div>
        </div>

        <!-- Compact Quick Info Box -->
        <div
          class="mt-6 rounded-xl border border-white/10 bg-black/25 px-4 py-3 text-[12px] text-zinc-400"
        >
          <div class="flex items-center justify-between">
            <span class="font-medium text-zinc-200">Smooth Move</span>
            <span class="font-mono text-emerald-400">Enabled</span>
          </div>
          <div class="mt-1 text-[11px] text-zinc-500">
            Natural curved pointer motion with layered precision.
          </div>
        </div>
      </div>

      <!-- Right Pane: Two-Column Kanban Board -->
      <div
        class="absolute grid grid-cols-2 gap-5 p-6"
        style="left:430px;top:0;width:618px;height:472px;"
      >
        <!-- In Progress Column (card center aligns with DRAG_CARD_TARGET 675, 274) -->
        <div
          class="flex flex-col rounded-2xl border border-white/10 bg-white/[0.025] p-4"
        >
          <div class="mb-4 flex items-center justify-between">
            <span
              class="text-[12px] font-semibold uppercase tracking-wider text-zinc-400"
            >
              In Progress
            </span>
            <span
              class="rounded-full bg-white/10 px-2 py-0.5 font-mono text-[11px] text-zinc-300"
            >
              {scene.cardState === "todo" ? "1" : "0"}
            </span>
          </div>

          {#if scene.cardState === "todo"}
            <div
              class="rounded-xl border border-indigo-400/50 p-4 shadow-xl"
              style="background:linear-gradient(135deg, rgba(99,102,241,0.24), rgba(30,41,59,0.84));"
            >
              <div class="flex items-center justify-between">
                <span
                  class="rounded bg-indigo-400/25 px-2 py-0.5 text-[10px] font-bold tracking-wide text-indigo-200"
                >
                  DRAG TARGET
                </span>
                <span class="font-mono text-[11px] text-zinc-400">#12</span>
              </div>
              <div class="mt-3 text-[15px] font-semibold text-white">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-zinc-300/85">
                Two-phase drag without touching the mouse.
              </p>
            </div>
          {:else}
            <div
              class="flex h-[132px] items-center justify-center rounded-xl border border-dashed border-white/12 text-[12px] text-zinc-500"
            >
              {scene.cardState === "dragging" ? "Dragging..." : "Moved to Done"}
            </div>
          {/if}
        </div>

        <!-- Done Column (drop center aligns with DONE_DROP_TARGET 960, 294) -->
        <div
          class="flex flex-col rounded-2xl border p-4"
          style={scene.cardState === "done"
            ? `border-color:rgba(52,211,153,${0.4 + scene.doneFlash * 0.5});background:rgba(16,185,129,${0.08 + scene.doneFlash * 0.14});`
            : "border-style:dashed;border-color:rgba(255,255,255,0.2);background:rgba(255,255,255,0.02);"}
        >
          <div class="mb-4 flex items-center justify-between">
            <span
              class="text-[12px] font-semibold uppercase tracking-wider text-emerald-300/90"
            >
              Done
            </span>
            <span
              class="rounded-full bg-emerald-400/15 px-2 py-0.5 font-mono text-[11px] text-emerald-300"
            >
              {scene.cardState === "done" ? "1" : "0"}
            </span>
          </div>

          {#if scene.cardState === "done"}
            <div
              class="rounded-xl border border-emerald-400/50 p-4 shadow-xl"
              style={`background:rgba(16,185,129,0.18);box-shadow:0 0 ${Math.round(scene.doneFlash * 30)}px rgba(52,211,153,0.4);`}
            >
              <div class="flex items-center justify-between">
                <span
                  class="rounded bg-emerald-400/25 px-2 py-0.5 text-[10px] font-bold tracking-wide text-emerald-200"
                >
                  DONE ✓
                </span>
                <span class="font-mono text-[11px] text-emerald-200/80"
                  >#12</span
                >
              </div>
              <div class="mt-3 text-[15px] font-semibold text-white">
                Ship v1.2 Release
              </div>
              <p class="mt-1.5 text-[12px] leading-relaxed text-emerald-100/80">
                Dropped cleanly via two-phase drag.
              </p>
            </div>
          {:else}
            <div
              class="flex h-[132px] items-center justify-center rounded-xl border border-dashed border-white/14 text-[12px] text-zinc-400"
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
      class="pointer-events-none absolute z-20 w-[240px] rounded-xl border border-indigo-300/80 p-3.5 text-white shadow-[0_24px_56px_rgba(0,0,0,0.75)]"
      style={`left:${scene.dragGhostPos.x}px;top:${scene.dragGhostPos.y}px;background:linear-gradient(135deg, rgba(49,46,129,0.96), rgba(24,27,48,0.96));transform:translate(-50%,-50%) rotate(1.8deg) scale(1.03);`}
    >
      <div class="flex items-center justify-between">
        <span class="text-[10px] font-bold tracking-wide text-indigo-300">
          DRAGGING
        </span>
        <span class="font-mono text-[10px] text-indigo-200/70">#12</span>
      </div>
      <div class="mt-1.5 text-[14px] font-semibold">Ship v1.2 Release</div>
    </div>
  {/if}

  <!-- Click / Drop Ripple Ring -->
  {#if scene.ripple}
    {@const diameter = 14 + easeOutCubic(scene.ripple.progress) * 52}
    <div
      class="pointer-events-none absolute z-25 rounded-full border-2"
      style={`left:${scene.ripple.x}px;top:${scene.ripple.y}px;width:${diameter}px;height:${diameter}px;transform:translate(-50%,-50%);border-color:${scene.ripple.color};opacity:${(1 - scene.ripple.progress) * 0.95};`}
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

  <!-- Crisp Virtual Mouse Pointer -->
  <div
    class="pointer-events-none absolute z-40"
    style={`left:${scene.pointerPos.x}px;top:${scene.pointerPos.y}px;transform:translate(-4px,-2px) scale(${scene.pointerGrabbing ? 0.92 : 1.08});`}
  >
    <svg
      width="26"
      height="26"
      viewBox="0 0 24 24"
      fill="none"
      style="filter:drop-shadow(0 4px 8px rgba(0,0,0,0.6));"
    >
      <path
        d="M4 3L18.5 11.4L11.7 13.1L8.9 19.6L4 3Z"
        fill={scene.pointerGrabbing ? "#818cf8" : "#ffffff"}
        stroke="#09090b"
        stroke-width="1.6"
        stroke-linejoin="round"
      />
    </svg>
  </div>

  <!-- Floating Bottom Keycap HUD -->
  <div
    class="pointer-events-none absolute bottom-[18px] left-1/2 z-50 -translate-x-1/2"
  >
    <div
      class="flex items-center gap-3.5 rounded-2xl border border-white/15 bg-zinc-950/90 px-4 py-2 text-white shadow-[0_14px_38px_rgba(0,0,0,0.65)]"
    >
      <div class="flex items-center gap-2 pr-3 border-r border-white/15">
        <span
          class="h-2 w-2 rounded-full"
          style={`background:${scene.runtime ? "#34d399" : "#818cf8"};`}
        ></span>
        <span
          class="text-[12px] font-semibold tracking-tight text-zinc-100 whitespace-nowrap"
        >
          {scene.hudPhase}
        </span>
      </div>

      <div class="flex items-center gap-1.5 min-w-[160px] justify-center">
        {#if scene.hudKeys.length > 0}
          {#each scene.hudKeys as keyItem, idx (idx)}
            <span
              class="inline-flex h-[26px] min-w-[28px] items-center justify-center rounded-md border px-2 font-mono text-[12px] font-bold"
              style={keyItem.fresh
                ? "border-color:#fafafa;background:#fafafa;color:#09090b;box-shadow:0 0 0 3px rgba(255,255,255,0.2);"
                : "border-color:rgba(255,255,255,0.22);background:rgba(255,255,255,0.1);color:#f4f4f5;"}
            >
              {keyItem.label}
            </span>
          {/each}
        {:else}
          <span class="text-[11px] font-medium text-zinc-400">
            ⌘ ; to activate Clickey
          </span>
        {/if}
      </div>
    </div>
  </div>

  <!-- Seamless Loop Reset Fade -->
  {#if scene.resetVeilOpacity > 0.001}
    <div
      class="pointer-events-none absolute inset-0 z-50 bg-[#0d0f17]"
      style={`opacity:${scene.resetVeilOpacity};`}
    ></div>
  {/if}
</div>
