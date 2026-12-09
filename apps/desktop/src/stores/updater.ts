import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { defineStore } from "pinia";
import { computed, ref } from "vue";

import { api, isDesktop } from "../services/tauri";

/**
 * 更新检查的状态机（ADR-0040）。
 *
 * 只做两件事：问「有没有新版」、把新版交给安装器。Windows 上安装器会先结束
 * 当前进程；关于页与 Manager 设置页必须提前说清楚。
 *
 * 状态放在 Pinia store：两个入口共用同一份事实，不会各查各的。
 */
export type UpdaterState =
  | { status: "idle" }
  | { status: "checking" }
  | { status: "upToDate" }
  | { status: "available"; version: string; notes?: string }
  | { status: "downloading"; percent: number }
  | { status: "installing" }
  | { status: "error"; message: string };

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export const useUpdaterStore = defineStore("updater", () => {
  const state = ref<UpdaterState>({ status: "idle" });
  /** 当前 exe 是否由 NSIS 安装器安装；null 表示还没查过。 */
  const installedBuild = ref<boolean | null>(null);

  /** check() 的返回对象只在本次会话里有效，下载要复用同一份。 */
  let pending: Update | null = null;
  let autoCheckScheduled = false;

  const busy = computed(
    () =>
      state.value.status === "checking" ||
      state.value.status === "downloading" ||
      state.value.status === "installing",
  );
  const portable = computed(() => installedBuild.value === false);

  function releasePending() {
    const current = pending;
    pending = null;
    if (current) void current.close().catch(() => undefined);
  }

  async function loadInstalledBuild(): Promise<boolean> {
    if (!isDesktop()) return false;
    if (installedBuild.value !== null) return installedBuild.value;
    installedBuild.value = await api.isInstalledBuild().catch(() => false);
    return installedBuild.value;
  }

  /**
   * `silent`：启动时的自动检查。失败就当没查过——离线、DNS 抽风都不该在
   * 关于页留一条红色报错，用户没主动问这件事。
   */
  async function checkForUpdate(options: { silent?: boolean } = {}): Promise<void> {
    if (!isDesktop() || busy.value) return;
    await loadInstalledBuild();

    state.value = { status: "checking" };
    try {
      const update = await check({ timeout: options.silent ? 15000 : 30000 });
      if (!update) {
        releasePending();
        state.value = { status: "upToDate" };
        return;
      }
      releasePending();
      pending = update;
      state.value = {
        status: "available",
        version: update.version,
        notes: update.body?.trim() || undefined,
      };
    } catch (error) {
      releasePending();
      state.value = options.silent
        ? { status: "idle" }
        : { status: "error", message: messageOf(error) };
    }
  }

  /** 关于页出现 5 秒后再查：先把界面渲染完，别和启动抢带宽与 CPU。 */
  function scheduleAutoCheck(delayMs = 5000): void {
    if (!isDesktop() || autoCheckScheduled) return;
    autoCheckScheduled = true;
    window.setTimeout(() => {
      // 用户在这 5 秒里已经手动查过，就不要覆盖他的结果。
      if (state.value.status === "idle") void checkForUpdate({ silent: true });
    }, delayMs);
  }

  async function installUpdate(): Promise<void> {
    if (!pending || state.value.status !== "available") return;
    if (!(await loadInstalledBuild())) return;

    const update = pending;
    try {
      state.value = { status: "downloading", percent: 0 };
      let downloaded = 0;
      let total = 0;
      await update.downloadAndInstall((event) => {
        switch (event.event) {
          case "Started":
            total = event.data.contentLength ?? 0;
            break;
          case "Progress":
            downloaded += event.data.chunkLength;
            if (total > 0) {
              state.value = {
                status: "downloading",
                percent: Math.min(99, Math.floor((downloaded / total) * 100)),
              };
            }
            break;
          case "Finished":
            break;
        }
      });
      state.value = { status: "installing" };
      // Windows 上安装器会先结束本进程，这一行通常走不到；
      // 留着是为了「安装器被用户取消」时还能把界面拉回来。
      await relaunch().catch(() => undefined);
    } catch (error) {
      state.value = { status: "error", message: messageOf(error) };
    }
  }

  async function openDownloadPage(): Promise<void> {
    await api.openReleasePage().catch(() => undefined);
  }

  return {
    state,
    installedBuild,
    busy,
    portable,
    loadInstalledBuild,
    checkForUpdate,
    scheduleAutoCheck,
    installUpdate,
    openDownloadPage,
  };
});
