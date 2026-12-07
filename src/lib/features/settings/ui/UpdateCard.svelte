<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { invoke } from "@tauri-apps/api/core";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import { t } from "$lib/i18n";
  import { isLinuxPlatform } from "$lib/shared/platform";
  import AppIcon from "$lib/features/settings/ui/AppIcon.svelte";
  import FieldLabel from "$lib/features/settings/ui/FieldLabel.svelte";
  import { controlButtonMdClass } from "$lib/features/settings/ui/control-classes";

  type UpdatePhase =
    | "idle"
    | "checking"
    | "upToDate"
    | "available"
    | "downloading"
    | "installed"
    | "error";

  type LinuxUpdateInfo = {
    latestVersion: string;
    releaseUrl: string;
  };

  const RELEASES_URL = "https://github.com/xhugoliu/clickey/releases/latest";
  const isLinux = isLinuxPlatform();

  let phase = $state<UpdatePhase>("idle");
  let currentVersion = $state("");
  let latestVersion = $state("");
  let releaseUrl = $state(RELEASES_URL);
  let progress = $state(0);
  let errorPhase = $state<"check" | "install" | "">("");
  let pendingUpdate = $state<Update | null>(null);

  const busy = $derived(phase === "checking" || phase === "downloading");
  const canCheck = $derived(!busy && phase !== "installed");

  onMount(() => {
    void (async () => {
      try {
        currentVersion = await getVersion();
      } catch {
        currentVersion = "";
      }
    })();
  });

  async function attemptCheck() {
    if (isLinux) {
      const result = await invoke<LinuxUpdateInfo | null>(
        "check_release_update",
      );
      if (result) {
        latestVersion = result.latestVersion;
        releaseUrl = result.releaseUrl;
        phase = "available";
      } else {
        phase = "upToDate";
      }
      return;
    }

    const update = await check();
    if (!update) {
      phase = "upToDate";
      return;
    }
    pendingUpdate = update;
    latestVersion = update.version;
    releaseUrl = `https://github.com/xhugoliu/clickey/releases/tag/v${update.version}`;
    phase = "available";
  }

  async function checkForUpdates() {
    if (!canCheck) {
      return;
    }
    phase = "checking";
    errorPhase = "";
    progress = 0;
    pendingUpdate = null;

    try {
      await attemptCheck();
    } catch {
      // 网络抖动很常见，自动重试一次再提示失败。
      await new Promise((resolve) => setTimeout(resolve, 900));
      try {
        await attemptCheck();
      } catch {
        errorPhase = "check";
        phase = "error";
      }
    }
  }

  async function downloadAndInstall() {
    if (!pendingUpdate || phase === "downloading") {
      return;
    }

    const update = pendingUpdate;
    phase = "downloading";
    errorPhase = "";
    progress = 0;

    let total = 0;
    let downloaded = 0;

    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          downloaded = 0;
          progress = 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            progress = Math.min(100, Math.round((downloaded / total) * 100));
          }
        } else if (event.event === "Finished") {
          progress = 100;
        }
      });
      phase = "installed";
      // macOS 会在安装后保留当前进程；Windows MSI 可能已随安装器退出。
      try {
        await relaunch();
      } catch {
        // 用户可以手动重新打开应用。
      }
    } catch {
      errorPhase = "install";
      phase = "error";
    }
  }

  async function restartNow() {
    try {
      await relaunch();
    } catch {
      // 忽略重启失败，页面会保留手动重启提示。
    }
  }

  async function openReleasePage() {
    try {
      await openUrl(releaseUrl);
    } catch {
      // 忽略打开失败。
    }
  }
</script>

<div>
  <FieldLabel text={$t("update.label")} icon="update" element="p" />
  <div class="mt-2 space-y-3">
    <p class="settings-text-secondary text-sm">
      {$t("update.currentVersion")}
      <span class="settings-text-primary font-medium">
        {currentVersion || "..."}
      </span>
    </p>

    {#if phase === "checking"}
      <p class="settings-text-muted text-sm">{$t("update.checking")}</p>
    {:else if phase === "upToDate"}
      <p class="settings-text-secondary text-sm">{$t("update.upToDate")}</p>
    {:else if phase === "available"}
      <p class="settings-text-secondary text-sm">
        {$t("update.available", { version: latestVersion })}
      </p>
      {#if isLinux}
        <p class="settings-text-muted text-sm">{$t("update.linuxHint")}</p>
      {/if}
    {:else if phase === "downloading"}
      <p class="settings-text-secondary text-sm">
        {$t("update.downloading")}
      </p>
      <div class="flex items-center gap-3">
        <div
          class="h-2 w-full max-w-sm overflow-hidden rounded-full"
          style="background: var(--settings-surface-subtle);"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={progress}
        >
          <div
            class="h-full rounded-full transition-[width]"
            style={`width: ${progress}%; background: var(--settings-accent);`}
          ></div>
        </div>
        <span class="settings-text-muted text-sm tabular-nums">{progress}%</span
        >
      </div>
    {:else if phase === "installed"}
      <p class="settings-text-secondary text-sm">{$t("update.installed")}</p>
    {:else if phase === "error"}
      <p class="settings-text-danger text-sm" role="alert">
        {errorPhase === "install"
          ? $t("update.installError")
          : $t("update.error")}
      </p>
    {/if}

    <div class="flex flex-wrap items-center gap-2">
      {#if phase === "available" && isLinux}
        <button
          type="button"
          class={controlButtonMdClass}
          onclick={openReleasePage}
        >
          <AppIcon name="export" />
          <span>{$t("update.openRelease")}</span>
        </button>
      {:else if phase === "available"}
        <button
          type="button"
          class={controlButtonMdClass}
          onclick={downloadAndInstall}
        >
          <AppIcon name="update" />
          <span>{$t("update.downloadAndInstall")}</span>
        </button>
      {:else if phase === "installed"}
        <button type="button" class={controlButtonMdClass} onclick={restartNow}>
          <AppIcon name="reset" />
          <span>{$t("update.restart")}</span>
        </button>
      {:else}
        <button
          type="button"
          class={controlButtonMdClass}
          onclick={checkForUpdates}
          disabled={!canCheck}
        >
          <AppIcon name="update" />
          <span
            >{phase === "checking"
              ? $t("update.checking")
              : $t("update.check")}</span
          >
        </button>
      {/if}

      {#if phase === "error" || (phase === "available" && !isLinux)}
        <button
          type="button"
          class={controlButtonMdClass}
          onclick={openReleasePage}
        >
          <AppIcon name="export" />
          <span>{$t("update.openRelease")}</span>
        </button>
      {/if}
    </div>
  </div>
</div>
