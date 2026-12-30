#!/usr/bin/env node
/**
 * Programmatically renders `screenshots/clickey-demo.webp` by driving
 * `site/src/demo/DemoScene.svelte` (backed by the real `$lib/core` engine)
 * on a deterministic virtual clock inside headless Chrome, then encoding
 * variable-frame-rate PNG frames with `img2webp`.
 *
 * Usage:
 *   npm run demo:render
 *   node scripts/render-demo.mjs --skip-build
 *   node scripts/render-demo.mjs --sample-dir /tmp/clickey-samples
 */

import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const DIST_DIR = path.join(ROOT, "dist-pages");
const OUTPUT_PATH = path.join(ROOT, "screenshots", "clickey-demo.webp");

const VIEWPORT_WIDTH = 1200;
const VIEWPORT_HEIGHT = 675;

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".webp": "image/webp",
  ".json": "application/json",
};

function parseArgs(argv) {
  const args = {
    skipBuild: false,
    output: OUTPUT_PATH,
    quality: 78,
    sampleDir: "",
  };
  for (let i = 0; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === "--skip-build") {
      args.skipBuild = true;
    } else if (token === "--output" && argv[i + 1]) {
      args.output = path.resolve(argv[++i]);
    } else if (token === "--quality" && argv[i + 1]) {
      args.quality = Number(argv[++i]) || 84;
    } else if (token === "--sample-dir" && argv[i + 1]) {
      args.sampleDir = path.resolve(argv[++i]);
    }
  }
  return args;
}

function findChrome() {
  const candidates = [
    process.env.CHROME_BIN,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);

  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }
  throw new Error(
    "Chrome/Chromium not found. Set CHROME_BIN to your Chrome executable.",
  );
}

function findImg2Webp() {
  const candidates = [
    process.env.IMG2WEBP_BIN,
    "/opt/homebrew/bin/img2webp",
    "/usr/local/bin/img2webp",
    "img2webp",
  ].filter(Boolean);

  for (const bin of candidates) {
    const probe = spawnSync(bin, ["-version"], { encoding: "utf8" });
    if (!probe.error && probe.status === 0) {
      return bin;
    }
  }
  throw new Error(
    "img2webp not found. Install webp (e.g. `brew install webp`).",
  );
}

function startStaticServer(rootDir) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || "/").split("?")[0];
      const relPath = urlPath === "/" ? "/index.html" : urlPath;
      const filePath = path.normalize(path.join(rootDir, relPath));

      if (!filePath.startsWith(rootDir) || !fs.existsSync(filePath)) {
        res.writeHead(404);
        res.end("Not Found");
        return;
      }

      const ext = path.extname(filePath).toLowerCase();
      res.writeHead(200, {
        "Content-Type": MIME_TYPES[ext] || "application/octet-stream",
        "Cache-Control": "no-store",
      });
      fs.createReadStream(filePath).pipe(res);
    });

    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        reject(new Error("Failed to resolve local server port."));
        return;
      }
      resolve({ server, port: address.port });
    });
  });
}

function launchChrome(chromeBin, profileDir) {
  return new Promise((resolve, reject) => {
    const proc = spawn(
      chromeBin,
      [
        "--headless=new",
        "--remote-debugging-port=0",
        `--window-size=${VIEWPORT_WIDTH},${VIEWPORT_HEIGHT}`,
        "--force-device-scale-factor=1",
        "--hide-scrollbars",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-timer-throttling",
        "--disable-renderer-backgrounding",
        `--user-data-dir=${profileDir}`,
        "about:blank",
      ],
      { stdio: ["ignore", "pipe", "pipe"] },
    );

    let stderr = "";
    const timer = setTimeout(() => {
      proc.kill("SIGKILL");
      reject(new Error(`Timed out waiting for Chrome DevTools:\n${stderr}`));
    }, 15000);

    proc.stderr.on("data", (chunk) => {
      stderr += chunk.toString();
      const match = stderr.match(
        /DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//,
      );
      if (match) {
        clearTimeout(timer);
        resolve({ proc, debugPort: Number(match[1]) });
      }
    });

    proc.on("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`Chrome exited early (${code}):\n${stderr}`));
    });
  });
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();

    ws.addEventListener("message", (event) => {
      const message = JSON.parse(String(event.data));
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        if (message.error) {
          reject(new Error(message.error.message || "CDP error"));
        } else {
          resolve(message.result);
        }
      }
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    this.ws.close();
  }
}

async function connectPageCdp(debugPort) {
  const res = await fetch(`http://127.0.0.1:${debugPort}/json/list`);
  const targets = await res.json();
  const pageTarget = targets.find(
    (entry) => entry.type === "page" && entry.webSocketDebuggerUrl,
  );
  if (!pageTarget) {
    throw new Error("Could not find Chrome page DevTools target.");
  }

  const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", () => resolve(), { once: true });
    ws.addEventListener("error", (err) => reject(err), { once: true });
  });
  return new CdpClient(ws);
}

async function evaluateJson(cdp, expression) {
  const result = await cdp.send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (result.exceptionDetails) {
    throw new Error(
      `Page evaluation failed: ${result.exceptionDetails.text || "unknown"}`,
    );
  }
  return result.result?.value;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const chromeBin = findChrome();
  const img2webpBin = findImg2Webp();

  if (!args.skipBuild) {
    console.log("Building Pages bundle for deterministic demo capture...");
    const build = spawnSync("npm", ["run", "pages:build"], {
      cwd: ROOT,
      stdio: "inherit",
    });
    if (build.status !== 0) {
      throw new Error("`npm run pages:build` failed.");
    }
  }

  if (!fs.existsSync(path.join(DIST_DIR, "index.html"))) {
    throw new Error("dist-pages/index.html not found. Run pages:build first.");
  }

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "clickey-demo-"));
  const profileDir = path.join(tempRoot, "chrome-profile");
  const framesDir = path.join(tempRoot, "frames");
  fs.mkdirSync(profileDir, { recursive: true });
  fs.mkdirSync(framesDir, { recursive: true });
  if (args.sampleDir) {
    fs.mkdirSync(args.sampleDir, { recursive: true });
  }

  const { server, port } = await startStaticServer(DIST_DIR);
  let chromeProc = null;
  let cdp = null;

  try {
    const launched = await launchChrome(chromeBin, profileDir);
    chromeProc = launched.proc;
    cdp = await connectPageCdp(launched.debugPort);

    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: VIEWPORT_WIDTH,
      height: VIEWPORT_HEIGHT,
      deviceScaleFactor: 1,
      mobile: false,
    });

    await cdp.send("Page.navigate", {
      url: `http://127.0.0.1:${port}/?renderDemo=1`,
    });

    // Wait for DemoScene mount and fonts
    for (let attempt = 0; attempt < 80; attempt += 1) {
      const ready = await evaluateJson(
        cdp,
        `Boolean(typeof window.__setDemoTime === "function" && Array.isArray(window.__DEMO_SCHEDULE__))`,
      );
      if (ready) {
        break;
      }
      await new Promise((r) => setTimeout(r, 50));
    }

    await evaluateJson(cdp, `document.fonts ? document.fonts.ready : true`);

    const schedule = await evaluateJson(cdp, `window.__DEMO_SCHEDULE__`);
    if (!Array.isArray(schedule) || schedule.length === 0) {
      throw new Error("DemoScene did not expose a valid __DEMO_SCHEDULE__.");
    }

    console.log(
      `Capturing ${schedule.length} deterministic frames at ${VIEWPORT_WIDTH}x${VIEWPORT_HEIGHT}...`,
    );

    const frameFiles = [];
    for (let i = 0; i < schedule.length; i += 1) {
      const { t, d } = schedule[i];
      await evaluateJson(
        cdp,
        `(async () => {
          window.__setDemoTime(${t});
          await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
          return true;
        })()`,
      );

      const shot = await cdp.send("Page.captureScreenshot", {
        format: "png",
        fromSurface: true,
      });
      const filename = path.join(
        framesDir,
        `frame_${String(i).padStart(4, "0")}.png`,
      );
      const buffer = Buffer.from(shot.data, "base64");
      fs.writeFileSync(filename, buffer);
      frameFiles.push({ filename, d, t });
    }

    if (args.sampleDir) {
      // Save representative keyframes for quick visual QA
      const sampleTargets = [
        0, 420, 820, 1100, 1560, 2600, 3500, 4100, 4520, 5050,
      ];
      for (const targetMs of sampleTargets) {
        const nearest = frameFiles.reduce((best, item) =>
          Math.abs(item.t - targetMs) < Math.abs(best.t - targetMs)
            ? item
            : best,
        );
        fs.copyFileSync(
          nearest.filename,
          path.join(
            args.sampleDir,
            `sample_${String(targetMs).padStart(5, "0")}ms.png`,
          ),
        );
      }
    }

    // Encode animated WebP with variable per-frame durations and delta-frame minimization
    fs.mkdirSync(path.dirname(args.output), { recursive: true });
    const img2webpArgs = [
      "-loop",
      "0",
      "-min_size",
      "-kmin",
      "15",
      "-kmax",
      "60",
      "-lossy",
      "-q",
      String(args.quality),
      "-m",
      "5",
    ];
    for (const item of frameFiles) {
      img2webpArgs.push(
        "-d",
        String(Math.max(10, Math.round(item.d))),
        item.filename,
      );
    }
    img2webpArgs.push("-o", args.output);

    console.log("Encoding animated WebP via img2webp...");
    const encode = spawnSync(img2webpBin, img2webpArgs, {
      encoding: "utf8",
      maxBuffer: 10 * 1024 * 1024,
    });
    if (encode.status !== 0) {
      throw new Error(
        `img2webp failed (${encode.status}):\n${encode.stderr || encode.stdout}`,
      );
    }

    const stats = fs.statSync(args.output);
    const totalMs = schedule.reduce((sum, item) => sum + item.d, 0);
    console.log(
      `Rendered ${path.relative(ROOT, args.output)} (${(stats.size / 1024).toFixed(1)} KB, ${schedule.length} frames, ${(totalMs / 1000).toFixed(2)}s loop).`,
    );
  } finally {
    if (cdp) {
      try {
        cdp.close();
      } catch {
        // Ignore close error
      }
    }
    if (chromeProc && chromeProc.exitCode === null) {
      await new Promise((resolve) => {
        const timer = setTimeout(() => {
          try {
            chromeProc.kill("SIGKILL");
          } catch {
            // Ignore kill error
          }
          resolve();
        }, 2000);
        chromeProc.once("exit", () => {
          clearTimeout(timer);
          resolve();
        });
        try {
          chromeProc.kill("SIGTERM");
        } catch {
          clearTimeout(timer);
          resolve();
        }
      });
    }
    server.closeAllConnections?.();
    server.close();
    try {
      fs.rmSync(tempRoot, {
        recursive: true,
        force: true,
        maxRetries: 5,
        retryDelay: 100,
      });
    } catch {
      // Ignore transient Chrome background flush in OS temp dir
    }
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
