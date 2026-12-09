<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import gsap from "gsap";
import { ArrowLeft, ChevronRight, Eye, EyeOff, FileKey2, FolderOpen, Info, KeyRound, LockKeyhole, MoreHorizontal, Plus, RotateCcw, ShieldCheck, Trash2, UnlockKeyhole, X } from "@lucide/vue";
import { errorMessage, managerApi } from "../api";
import { errorCategoryKey, useManagerI18n } from "../i18n";
import { doorSkinOptions } from "../skins";
import { useManagerStore } from "../store/manager";
import { useSettingsStore } from "../../stores/settings";
import SelectMenu from "../../components/ui/SelectMenu.vue";
import VaultDoor from "./VaultDoor.vue";
import type { AppearanceSettings, RegistryEntry, VaultStatus } from "../types";

const props = defineProps<{
  status: VaultStatus;
  initError: string;
  isMock: boolean;
  registry: RegistryEntry[];
  initialVaultPath: string | null;
}>();
const emit = defineEmits<{ appearance: [patch: Partial<AppearanceSettings>]; "single-file": [] }>();
const store = useManagerStore();
const settingsStore = useSettingsStore();
const t = useManagerI18n();
const themeOptions = computed(() => [
  { value: "system", label: t.value("system") },
  { value: "light", label: t.value("light") },
  { value: "dark", label: t.value("dark") },
]);
/** 门皮选项：四款全保留（ADR-0023），默认 skin-01；与设置页共用 doorSkinOptions。 */
const skinOptions = computed(() => doorSkinOptions((key) => t.value(key)));
const mode = ref<"welcome" | "create" | "delete" | "single">("welcome");
const name = ref("Personal Vault");
const parentDir = ref("");
const vaultPath = ref(props.status.path ?? (props.isMock ? "D:\\PrivateVaults\\Personal Vault.pvmvault" : ""));
const password = ref("");
const unlockMode = ref<"password" | "recovery">("password");
const confirm = ref("");
const acknowledged = ref(false);
const showPassword = ref(false);
const errorCategory = ref("");
const rateLimitSeconds = ref(0);
let rateLimitTimer: number | undefined;
const choosing = ref(false);
const locationError = ref("");
const openMenuPath = ref<string | null>(null);
const deleteTarget = ref<RegistryEntry | null>(null);
const deleteMode = ref<"password" | "recovery">("password");
const deletePassword = ref("");
const deleteRecovery = ref("");
const deleteAcknowledged = ref(false);
/** 金库之门状态机（ADR-0023 修订，ADR-0026）：idle → open → trying（拒绝动画）→ opening+entering（铰链开门序列）。 */
const phase = ref<"idle" | "open" | "trying" | "opening" | "entering">("idle");
/** 拒绝动画期间暂存错误分类：动画播完（refuse-done）才显示文案（ADR-0026 决策 3）。 */
const refusedCategory = ref("");
/** 真实金库门组件引用（ADR-0026：门体 SVG 与 GSAP 编排集中在组件内）。 */
const doorRef = ref<InstanceType<typeof VaultDoor> | null>(null);
/** 启动直达时跳过移门动画：挂载后短暂禁用 transition。 */
const noAnim = ref(false);
/** 右下角整合菜单（外观 + 低频操作）展开状态。 */
const menuOpen = ref(false);
const manageOpen = ref(false);
const drawerInput = ref<HTMLInputElement | null>(null);
const doorMenu = ref<HTMLElement | null>(null);
/** ADR-0025 v13：门场景根节点，切换前读取内室圆实际中心供圆窗对齐（归位后内室中心 ≠ 视口中心，避免断层）。 */
const sceneRef = ref<HTMLElement | null>(null);

/** 删除的是当前已解锁的保险箱：按 ADR-0022 必须重新输入密码（不允许恢复码）。 */
const deletingUnlocked = computed(() => Boolean(deleteTarget.value && store.status.path === deleteTarget.value.path));

/** 主门对应的保险箱：当前解锁目标（vaultPath）在注册表中解析；空注册表为 null。 */
const otherEntries = computed(() => props.registry.filter((item) => item.path !== vaultPath.value));
const emptyRegistry = computed(() => props.registry.length === 0);
const activeVaultName = computed(() => {
  const entry = props.registry.find((item) => item.path === vaultPath.value);
  if (entry) return entry.name;
  const stem = vaultPath.value.split(/[\\/]/).pop()?.replace(/\.pvmvault$/i, "") ?? "";
  return stem;
});
function formatTime(unixSeconds: number): string {
  if (!unixSeconds) return "—";
  const date = new Date(unixSeconds * 1000);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

const strength = computed(() => {
  const value = password.value;
  let score = 0;
  if (value.length >= 8) score += 1;
  if (value.length >= 14) score += 1;
  if (/[a-z]/.test(value) && /[A-Z]/.test(value)) score += 1;
  if (/\d/.test(value) && /[^\w\s]/.test(value)) score += 1;
  return score;
});
const strengthKey = computed(() => ["strengthWeak", "strengthFair", "strengthGood", "strengthStrong"][Math.min(strength.value, 3)]);
const canCreate = computed(() => name.value.trim() && parentDir.value.trim() && password.value && password.value === confirm.value && acknowledged.value);
/** v2-稿1 单输入框：密码/恢复码共用 password，由密钥图标切换模式。 */
const canUnlock = computed(() => vaultPath.value.trim() && (props.isMock || Boolean(password.value.trim())));
/** ADR-0026：拒绝动画期间抑制 store 错误文案（store 在校验失败瞬间即写入 error），动画结束再显示 */
const suppressError = ref(false);
const localError = computed(() => (suppressError.value ? "" : store.error || props.initError));
const createError = computed(() => {
  const key = errorCategoryKey(errorCategory.value);
  return errorCategory.value && key !== "errorTitle" ? t.value(key) : localError.value;
});
const errorKey = computed(() => errorCategoryKey(errorCategory.value || (localError.value.includes("wrong_password") ? "wrong_password" : localError.value.includes("corrupt") ? "corrupt" : "")));

function stopRateLimitTimer() {
  if (rateLimitTimer !== undefined) window.clearInterval(rateLimitTimer);
  rateLimitTimer = undefined;
  rateLimitSeconds.value = 0;
}
function startRateLimitTimer(seconds: number) {
  stopRateLimitTimer();
  rateLimitSeconds.value = Math.max(0, Math.floor(seconds));
  if (!rateLimitSeconds.value) return;
  rateLimitTimer = window.setInterval(() => {
    rateLimitSeconds.value = Math.max(0, rateLimitSeconds.value - 1);
    if (!rateLimitSeconds.value) stopRateLimitTimer();
  }, 1000);
}
watch(mode, () => {
  password.value = "";
  confirm.value = "";
  unlockMode.value = "password";
  acknowledged.value = false;
  showPassword.value = false;
  errorCategory.value = "";
  locationError.value = "";
  suppressError.value = false;
  stopRateLimitTimer();
  /* 视图切换时若仍有未完成的延迟解锁，先回退后端状态，避免半解锁残留（abortUnlock 在无 pending 时安全返回） */
  if (phase.value === "trying" || phase.value === "opening" || phase.value === "entering") void store.abortUnlock();
  phase.value = "idle";
  manageOpen.value = false;
  menuOpen.value = false;
  doorRef.value?.reset();
  resetChamberLight();
});

/** 主门目标被删除/从列表移除（或直达目标已失效）后，自动回退为注册表新首项（ADR-0023）。 */
watch([() => props.registry, () => vaultPath.value], ([registry]) => {
  if (phase.value !== "idle" && phase.value !== "open") return;
  if (registry.length && !registry.some((item) => item.path === vaultPath.value)) {
    vaultPath.value = registry[0].path;
  }
});

/** 切换解锁目标并清空表单、错误与限速状态（主门门态与托盘内切换共用）。
 *  必须同时清 store.error：localError 会回读它，否则换箱后仍显示上一个保险箱的错误文案。 */
function retargetVault(path: string) {
  vaultPath.value = path;
  password.value = "";
  unlockMode.value = "password";
  errorCategory.value = "";
  locationError.value = "";
  suppressError.value = false;
  refusedCategory.value = "";
  store.error = "";
  stopRateLimitTimer();
  doorRef.value?.onInput("");
}

/** 打开金库门并滑出解锁托盘，切换到指定保险箱（默认当前 vaultPath）；空注册表/动画进行中不展开。
 *  ADR-0023 修订：托盘已打开（phase === "open"）时点击下方其他保险箱，就地切换目标保险箱并重置表单，
 *  不关闭托盘也不重播移门动画——否则用户必须先关托盘才能换箱。 */
function openDrawer(path?: string) {
  if (emptyRegistry.value) return;
  if (phase.value === "open") {
    if (path && path !== vaultPath.value) {
      retargetVault(path);
      drawerInput.value?.focus();
    }
    return;
  }
  if (phase.value !== "idle") return;
  menuOpen.value = false;
  if (path && path !== vaultPath.value) retargetVault(path);
  phase.value = "open";
  doorRef.value?.onInput("");
  window.setTimeout(() => drawerInput.value?.focus(), 460);
}
/** 关闭托盘回 idle（反向动画）或取消进行中的解锁（延迟解锁/拒绝动画回退）。 */
function closeDrawer() {
  if (phase.value === "trying" || phase.value === "opening" || phase.value === "entering") {
    void store.abortUnlock();
    doorRef.value?.reset();
    phase.value = "idle";
  } else {
    doorRef.value?.reset();
    phase.value = "idle";
  }
  resetChamberLight();
  password.value = "";
  unlockMode.value = "password";
  errorCategory.value = "";
  suppressError.value = false;
  stopRateLimitTimer();
}
/** 密钥图标：切换 密码/恢复码 模式（无文字链接，ADR-0023）；开锁序列期间禁用。 */
function toggleCredential() {
  if (phase.value !== "open") return;
  unlockMode.value = unlockMode.value === "password" ? "recovery" : "password";
  password.value = "";
  errorCategory.value = "";
  doorRef.value?.onInput("");
}
/** 校验通过后的开锁序列（ADR-0023 修订，ADR-0025 v13/v14 衔接，ADR-0026）：
 *  转盘对齐 → 齿轮组收回 6 栓 → 咚 → 铰链开门（96°+4° 过冲 → 越过 90° 淡出，ADR-0031）→ 内室暖光点亮（gears-done 时）→
 *  门+内室归位（CSS .opening 并行）→ 开门序列播完（opened 事件）读取内室圆并延迟解锁。
 *  时长由组件 GSAP 时间轴驱动；reduced-motion 由组件 REDUCED 分支快速降级。 */
function playOpenSequence() {
  password.value = "";
  /* 先 opening 触发门+内室的归位过渡（CSS transition 从 open 态起跳），再进 entering（托盘淡出） */
  phase.value = "opening";
  void nextTick(() => { phase.value = "entering"; });
  doorRef.value?.playOpen();
}
/** gears-done：铰链开门开始，内室暖灯点亮（ADR-0026 决策 4）。 */
function onGearsDone() {
  const chamber = sceneRef.value?.querySelector(".pv-door-chamber");
  if (chamber) gsap.to(chamber, { "--lit": 1, duration: 1.1, ease: "power1.inOut" });
}
/** 取消/回退时内室暖光复位（否则下次开门会跳过点亮，直接是亮的） */
function resetChamberLight() {
  const chamber = sceneRef.value?.querySelector(".pv-door-chamber");
  if (chamber) gsap.set(chamber, { "--lit": 0 });
}
/** opened：开门序列播完，读取内室圆实际中心/尺寸写入 CSS 变量后延迟解锁（圆窗无缝承接）。 */
function onDoorOpened() {
  confirmEnter();
}
/** 切换前读取内室圆（chamber）实际中心与尺寸写入 CSS 变量，圆窗 clip-path 以此为圆心/直径放大，
 *  与门页内室圆无缝对齐（ADR-0025 v13/v14；ADR-0026：内室为门洞约 82.8% 门径，圆窗初始尺寸取实测宽度）。 */
function confirmEnter() {
  const slide = sceneRef.value?.querySelector(".pv-door-slide");
  const chamber = sceneRef.value?.querySelector(".pv-door-chamber");
  if (slide && chamber) {
    // 强制归位过渡立即完成（定时器与 CSS transition 时钟可能有毫秒偏差），保证读到最终中心
    (slide as HTMLElement).style.transition = "none";
    const r = chamber.getBoundingClientRect();
    document.documentElement.style.setProperty("--pv-enter-x", `${r.left + r.width / 2}px`);
    document.documentElement.style.setProperty("--pv-enter-y", `${r.top + r.height / 2}px`);
    // ADR-0026：内室为门洞（约 82.8% 门径），圆窗初始直径取内室实际宽度，切换帧间无缝
    document.documentElement.style.setProperty("--pv-enter-door-d", `${r.width}px`);
    // ADR-0025 v14：金环随圆窗同步放大——圆窗 clip-path 由内室直径放大到 circle 120%（半径 = 1.2 × 对角/√2），
    // 金环缩放比 = 终点半径 / 内室半径，随窗口尺寸精确贴合圆窗边缘。
    const body = document.querySelector(".pv-app-body")?.getBoundingClientRect();
    if (body && body.width > 0 && r.width > 0) {
      const diagonal = Math.sqrt(body.width ** 2 + body.height ** 2);
      const scale = (1.2 * diagonal * 2) / (Math.sqrt(2) * r.width);
      document.documentElement.style.setProperty("--pv-enter-ring-scale", String(scale));
    }
  }
  store.confirmUnlock();
}
/** 拒绝动画中段（refuse-clear）：清空凭据，转盘由组件自行回退一整圈（ADR-0026 决策 3）。 */
function onRefuseClear() {
  password.value = "";
}
/** 拒绝动画播完（refuse-done）：解除错误抑制，显示错误文案并回焦点。 */
function onRefuseDone() {
  suppressError.value = false;
  errorCategory.value = refusedCategory.value;
  phase.value = "open";
  void nextTick(() => drawerInput.value?.focus());
}
/** 输入联动：密码/恢复码每键入一个字符转盘实时转动（ADR-0026 决策 5）；拒绝动画期间禁用。 */
function onCredentialInput() {
  if (phase.value !== "open") return;
  doorRef.value?.onInput(password.value);
}
/** 校验失败且凭据错误（wrong_password，含旧代际回退失败）：播放拒绝动画，文案在动画结束后显示。 */
function playRefuse(category: string) {
  refusedCategory.value = category;
  suppressError.value = true; /* 拒绝动画期间不显示文案，refuse-done 解除 */
  phase.value = "trying";
  doorRef.value?.playRefuse();
}
/** Esc：优先关闭右下角菜单/管理弹层，其次按状态机回退。 */
function onKeydown(event: KeyboardEvent) {
  if (event.key !== "Escape" || mode.value !== "welcome") return;
  if (menuOpen.value) { menuOpen.value = false; return; }
  if (manageOpen.value) { manageOpen.value = false; return; }
  if (phase.value !== "idle") closeDrawer();
}
/** 点击菜单面板之外区域关闭菜单（体验优化）；排除 SelectMenu 弹层（Teleport 到 body）。 */
function onWindowPointerDown(event: PointerEvent) {
  if (!menuOpen.value) return;
  const target = event.target as Node;
  if (doorMenu.value?.contains(target)) return;
  if (target instanceof Element && target.closest(".ui-select-content, .ui-select")) return;
  menuOpen.value = false;
}
/** Dock 行横向滚动：滚轮纵向滚动转横向（仅在可滚动时接管）。 */
function onOthersWheel(event: WheelEvent) {
  const el = event.currentTarget as HTMLElement;
  if (el.scrollWidth <= el.clientWidth) return;
  event.preventDefault();
  el.scrollLeft += event.deltaY;
}

onMounted(() => {
  if (props.initialVaultPath) {
    vaultPath.value = props.initialVaultPath;
    // 启动直达 / 锁定回当前保险箱：直接显示解锁界面，跳过移门动画（ADR-0023）。
    noAnim.value = true;
    phase.value = "open";
    void nextTick(() => {
      window.setTimeout(() => { noAnim.value = false; }, 700);
      drawerInput.value?.focus();
    });
  }
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("pointerdown", onWindowPointerDown);
});

async function chooseVaultLocation() {
  choosing.value = true;
  locationError.value = "";
  try {
    const result = await managerApi.choosePath("vaultFolder");
    if (result) parentDir.value = Array.isArray(result) ? result[0] ?? "" : result;
  } catch (cause) {
    locationError.value = `${t.value("locationChooseFailed")} ${errorMessage(cause)}`;
  } finally { choosing.value = false; }
}
async function submitCreate() {
  if (!canCreate.value) return;
  try {
    await store.createVault(parentDir.value.trim(), name.value.trim(), password.value);
  } catch (cause) {
    errorCategory.value = typeof cause === "object" && cause !== null && "detail" in cause ? String((cause as { detail: { category: string } }).detail.category) : "";
  } finally {
    password.value = ""; confirm.value = "";
  }
}
async function submitUnlock() {
  if (!canUnlock.value || phase.value !== "open") return;
  const credential = password.value.trim();
  // 点击即转：真实环境 KDF 校验可能耗时数百毫秒以上，先让齿轮机构运转，避免「点了没反应」的卡死观感
  doorRef.value?.playPending();
  try {
    if (unlockMode.value === "recovery") {
      await store.openVault(vaultPath.value.trim(), undefined, credential, true);
    } else {
      await store.openVault(vaultPath.value.trim(), credential, undefined, true);
    }
    playOpenSequence();
  } catch (cause) {
    const category = typeof cause === "object" && cause !== null && "detail" in cause ? String((cause as { detail: { category: string } }).detail.category) : "";
    if (category === "wrong_password") {
      // ADR-0026：凭据错误播放拒绝动画，文案与焦点在动画结束后恢复（refuse-done）
      playRefuse(category);
    } else {
      // 非凭据错误（限速/路径不可用/损坏）：停掉待验证运转，恢复静态门面
      doorRef.value?.reset();
      password.value = "";
      errorCategory.value = category;
      if (category === "rate_limited") {
        try {
          startRateLimitTimer(await managerApi.getRateLimitStatus(vaultPath.value.trim()));
        } catch {
          /* Keep the generic rate-limit message. */
        }
      }
    }
  }
}
async function submitPreviousHeader() {
  // 旧代际回退必须携带当前输入的密码（ADR-0023 L59）；非 mock 密码为空时不允许提交。
  if (!vaultPath.value.trim() || phase.value !== "open" || (!props.isMock && !password.value.trim())) return;
  doorRef.value?.playPending();
  try {
    await store.openPreviousGeneration(vaultPath.value.trim(), password.value.trim(), true);
    playOpenSequence();
  } catch (cause) {
    const category = typeof cause === "object" && cause !== null && "detail" in cause ? String((cause as { detail: { category: string } }).detail.category) : "";
    if (category === "wrong_password") {
      playRefuse(category);
    } else {
      doorRef.value?.reset();
      password.value = "";
      errorCategory.value = category;
    }
  }
}
function go(next: typeof mode.value) { mode.value = next; }

async function chooseAndRegister() {
  choosing.value = true;
  locationError.value = "";
  try {
    const result = await managerApi.choosePath("vault");
    if (result) {
      const path = Array.isArray(result) ? result[0] ?? "" : result;
      if (!path) return;
      try {
        const entry = await store.registerVault(path);
        if (entry) openDrawer(entry.path);
      } catch (cause) {
        locationError.value = `${t.value("registerFail")} ${errorMessage(cause)}`;
      }
    }
  } catch (cause) {
    locationError.value = `${t.value("locationChooseFailed")} ${errorMessage(cause)}`;
  } finally { choosing.value = false; }
}
/** 管理弹层：解锁某条目 → 关弹层、切主门并开门。 */
function manageUnlock(entry: RegistryEntry) {
  manageOpen.value = false;
  openDrawer(entry.path);
}
function startDelete(entry: RegistryEntry) {
  deleteTarget.value = entry;
  deletePassword.value = "";
  deleteRecovery.value = "";
  deleteAcknowledged.value = false;
  deleteMode.value = "password";
  manageOpen.value = false;
  mode.value = "delete";
}
async function submitDelete() {
  const target = deleteTarget.value;
  if (!target) return;
  const credentialMode = deletingUnlocked.value ? "password" : deleteMode.value;
  const credential = credentialMode === "recovery" ? deleteRecovery.value : deletePassword.value;
  if (!credential || !deleteAcknowledged.value) return;
  try {
    await store.deleteVault(target.path, credentialMode === "recovery" ? undefined : credential, credentialMode === "recovery" ? credential : undefined);
    store.notify(t.value("vaultDeleted"), "success");
    deleteTarget.value = null;
    mode.value = "welcome";
  } catch (cause) {
    errorCategory.value = typeof cause === "object" && cause !== null && "detail" in cause ? String((cause as { detail: { category: string } }).detail.category) : "";
  }
}
async function confirmRemove(entry: RegistryEntry) {
  try {
    await store.unregisterVault(entry.path);
    store.notify(t.value("vaultRemoved"), "success");
  } catch { /* Store exposes the safe category/code. */ }
}
/** 解锁失败且路径不可用：提供一键移除注册。 */
async function removeUnavailableEntry() {
  const entry = props.registry.find((item) => item.path === vaultPath.value);
  if (entry) await confirmRemove(entry);
}

onBeforeUnmount(() => {
  password.value = ""; confirm.value = "";
  stopRateLimitTimer();
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("pointerdown", onWindowPointerDown);
});
</script>

<template>
  <main id="manager-main" class="pv-main pv-welcome-main" tabindex="-1">
    <div v-if="isMock" class="pv-mock-banner" role="status"><Info :size="15" />{{ t("mockBanner") }}</div>

    <!-- 金库之门（主页面） -->
    <section v-if="mode === 'welcome'" class="pv-door-page" aria-labelledby="door-title">
      <div class="pv-door-wall" aria-hidden="true"></div>
      <div class="pv-door-glow" aria-hidden="true"></div>
      <div class="pv-door-floor" aria-hidden="true"></div>

      <header class="pv-door-top" :class="{ 'is-hidden': phase !== 'idle' }">
        <span class="pv-door-brand"><span class="pv-door-brand-badge"><LockKeyhole :size="18" /></span><span><strong id="door-title">{{ t("appName") }}</strong><small>{{ t("managerName") }} · {{ t("localEncryption") }}</small></span></span>
      </header>

      <div class="pv-door-stage">
        <div class="pv-door-scene" ref="sceneRef" :class="{ 'no-anim': noAnim, open: phase === 'open', opening: phase === 'opening' || phase === 'entering', entering: phase === 'entering' }">
          <div class="pv-door-halo" aria-hidden="true"></div>

          <div class="pv-door-slide">
            <!-- 内室（门洞约 82.8% 门径）：库内保险箱格 + 暖灯，铰链开门瞬间点亮（ADR-0026 决策 4） -->
            <div class="pv-door-chamber" aria-hidden="true">
              <span class="pv-chamber-boxes"><i v-for="n in 90" :key="n" :class="{ tall: n > 72 }" /></span>
              <span class="pv-chamber-lamp"></span>
              <!-- ADR-0027 D9：纵深提示——同心内阴影由深到浅 + 底缘渐隐，读作有纵深的库室 -->
              <span class="pv-chamber-depth"></span>
            </div>

            <!-- 真实金库门：门框（钢环/锁座/六角螺栓/铰链）+ 警报红圈 + 门体（齿轮机构/刻度转盘/螺栓） -->
            <VaultDoor ref="doorRef"
              :disabled="emptyRegistry || phase !== 'idle'"
              :ariaLabel="emptyRegistry ? t('vaultDoorEmpty') : `${t('unlock')} ${activeVaultName}`"
              @door-click="openDrawer()" @gears-done="onGearsDone" @opened="onDoorOpened"
              @refuse-clear="onRefuseClear" @refuse-done="onRefuseDone" />
          </div>

          <!-- 解锁托盘：v2-稿1 鎏金铭牌表单 -->
          <div class="pv-tray" role="dialog" :aria-label="`${t('unlock')} ${activeVaultName}`" aria-modal="false" :inert="phase === 'idle'">
            <form class="pv-vf" @submit.prevent="submitUnlock">
              <div class="pv-vf-engrave">UNLOCK</div>
              <h3 class="pv-vf-title" :title="activeVaultName">{{ activeVaultName }}</h3>
              <div class="pv-vf-field">
                <label :for="'pv-door-credential'">{{ unlockMode === "password" ? "PASSWORD" : "RECOVERY CODE" }}</label>
                <div class="pv-vf-row">
                  <span class="pv-vf-keyicon" :class="{ on: unlockMode === 'recovery' }" role="button" tabindex="0"
                    :title="t('recoveryCode')" :aria-label="t('recoveryCode')" :aria-pressed="unlockMode === 'recovery'"
                    @click="toggleCredential" @keydown.enter.space.prevent="toggleCredential">
                    <KeyRound :size="15" />
                  </span>
                  <input ref="drawerInput" id="pv-door-credential" v-model="password" class="pv-vf-slot"
                    :type="unlockMode === 'recovery' ? 'text' : 'password'"
                    :placeholder="unlockMode === 'recovery' ? '— — — — —' : '· · · · ·'"
                    autocomplete="off" spellcheck="false" :required="!isMock"
                    :disabled="phase === 'trying'" @input="onCredentialInput" />
                </div>
              </div>
              <button class="pv-vf-key" type="submit"
                :disabled="!canUnlock || store.busy === 'open' || phase === 'trying' || phase === 'opening' || phase === 'entering'">
                {{ t("unlockNow") }}
              </button>
            </form>

            <div class="pv-tray-err" role="alert">
              <template v-if="errorKey === 'pathUnavailable'">
                <span class="pv-tray-target">{{ vaultPath }}</span>
                <p>{{ t("pathUnavailable") }}</p>
                <button v-if="props.registry.some((item) => item.path === vaultPath)" class="pv-button pv-button-sm" type="button" @click="removeUnavailableEntry"><X :size="13" />{{ t("removeFromList") }}</button>
              </template>
              <template v-else-if="localError">
                <strong>{{ t(errorKey) }}</strong>
                <p>{{ errorKey === "wrongPassword" ? t("wrongPasswordBody") : errorKey === "corruptHeader" ? t("corruptHeaderBody") : errorKey === "rateLimited" ? t("rateLimited") : localError }}</p>
                <small v-if="errorKey === 'rateLimited' && rateLimitSeconds > 0">{{ t("rateLimitedSeconds", { seconds: rateLimitSeconds }) }}</small>
              </template>
              <template v-if="errorKey === 'corruptHeader'">
                <p>{{ t("previousHeaderBody") }}</p>
                <button class="pv-button pv-button-sm" type="button" @click="submitPreviousHeader"><RotateCcw :size="13" />{{ t("tryPreviousHeader") }}</button>
              </template>
            </div>
          </div>
        </div>

        <!-- 空注册表：创建 / 打开已有双入口 -->
        <div v-if="emptyRegistry" class="pv-door-empty-actions">
          <button class="pv-door-empty-card" type="button" @click="go('create')"><span class="pv-door-empty-icon"><Plus :size="20" /></span><span><strong>{{ t("createVault") }}</strong><small>{{ t("createVaultBody") }}</small></span><ChevronRight :size="16" /></button>
          <button class="pv-door-empty-card" type="button" :disabled="choosing" @click="chooseAndRegister"><span class="pv-door-empty-icon"><FolderOpen :size="20" /></span><span><strong>{{ t("openExisting") }}</strong><small>{{ t("openVaultBody") }}</small></span><ChevronRight :size="16" /></button>
        </div>

        <!-- 其他保险箱条（稿1 格墙：单行金属格 + 滚轮横向滚动） -->
        <div v-else-if="otherEntries.length" class="pv-others">
          <div class="pv-others-head"><span>{{ t("otherVaults") }}</span></div>
          <div class="pv-others-row" @wheel="onOthersWheel">
            <button v-for="(entry, index) in otherEntries" :key="entry.path" class="pv-mini-vault" type="button"
              :title="`${entry.name} · ${t('lastUsed', { time: formatTime(entry.lastUsedAt) })}`"
              :aria-label="`${t('unlock')} ${entry.name}`"
              @click="openDrawer(entry.path)">
              <span class="pv-mini-num">{{ String(index + 1).padStart(2, "0") }}</span>
              <span class="pv-mini-door"><i></i></span>
              <span class="pv-mini-name">{{ entry.name }}</span>
            </button>
          </div>
        </div>
      </div>

      <!-- 整合菜单按钮：外观（主题/门皮）+ 低频操作（创建/打开/管理/单文件工具） -->
      <div ref="doorMenu" class="pv-door-menu">
        <button class="pv-door-menu-btn" type="button" :aria-label="t('moreActions')" :aria-expanded="menuOpen" @click="menuOpen = !menuOpen"><MoreHorizontal :size="18" /></button>
        <div v-if="menuOpen" class="pv-door-menu-pop" role="menu" :aria-label="t('moreActions')">
          <div class="pv-door-menu-group">
            <span class="pv-door-menu-label">{{ t("appearanceTheme") }}</span>
            <SelectMenu :model-value="settingsStore.settings.theme" :options="themeOptions" :aria-label="t('appearanceTheme')" @update:model-value="emit('appearance', { theme: $event as AppearanceSettings['theme'] })" />
            <span class="pv-door-menu-label">{{ t("appearanceSkin") }}</span>
            <SelectMenu :model-value="store.appearance.doorSkin" :options="skinOptions" :aria-label="t('appearanceSkin')" @update:model-value="emit('appearance', { doorSkin: $event as AppearanceSettings['doorSkin'] })" />
          </div>
          <span class="pv-door-menu-sep"></span>
          <div class="pv-door-menu-group">
            <button type="button" role="menuitem" @click="menuOpen = false; go('create')"><Plus :size="14" />{{ t("createVault") }}</button>
            <button type="button" role="menuitem" :disabled="choosing" @click="menuOpen = false; chooseAndRegister()"><FolderOpen :size="14" />{{ t("openExisting") }}</button>
            <button type="button" role="menuitem" @click="menuOpen = false; manageOpen = true"><LockKeyhole :size="14" />{{ t("manageVaults") }}</button>
            <button type="button" role="menuitem" @click="menuOpen = false; go('single')"><FileKey2 :size="14" />{{ t("singleFileTool") }}</button>
          </div>
        </div>
      </div>
    </section>

    <section v-else-if="mode === 'create'" class="pv-form-view" aria-labelledby="create-title">
      <button class="pv-button pv-button-ghost pv-back" type="button" @click="go('welcome')"><ArrowLeft :size="16" />{{ t("back") }}</button>
      <form class="pv-form-card" @submit.prevent="submitCreate">
        <p class="pv-eyebrow">{{ t("newVault") }}</p><h1 id="create-title">{{ t("createTitle") }}</h1><p>{{ t("createBody") }}</p>
        <div class="pv-form-grid">
          <label class="pv-field"><span>{{ t("name") }}</span><input v-model="name" autocomplete="off" required maxlength="1024" /></label>
          <label class="pv-field"><span>{{ t("location") }}</span><span class="pv-input-group"><input v-model="parentDir" :placeholder="t('locationPlaceholder')" autocomplete="off" required @input="locationError = ''" /><button class="pv-button" type="button" :disabled="choosing" @click="chooseVaultLocation"><FolderOpen :size="16" />{{ t("choose") }}</button></span><small v-if="locationError" class="pv-field-error" role="alert">{{ locationError }}</small></label>
          <label class="pv-field"><span>{{ t("password") }}</span><span class="pv-password-wrap"><input v-model="password" :type="showPassword ? 'text' : 'password'" autocomplete="new-password" required /><button class="pv-icon-button" type="button" :aria-label="showPassword ? t('hidePassword') : t('showPassword')" :aria-pressed="showPassword" @click="showPassword = !showPassword"><EyeOff v-if="showPassword" :size="17" /><Eye v-else :size="17" /></button></span><span class="pv-strength"><span class="pv-strength-track" :data-score="strength" aria-hidden="true"><i v-for="index in 4" :key="index" :class="{ filled: index <= strength }" /></span><small>{{ password ? t(strengthKey) : t("passwordStrength") }}</small></span></label>
          <label class="pv-field"><span>{{ t("confirmPassword") }}</span><input v-model="confirm" type="password" autocomplete="new-password" required :aria-invalid="Boolean(confirm && password !== confirm)" /><small v-if="confirm && password !== confirm" class="pv-field-error">{{ t("confirmPassword") }}: {{ t("wrongPasswordBody") }}</small></label>
        </div>
        <div class="pv-alert pv-alert-warning"><ShieldCheck :size="19" /><div><strong>{{ t("noRecovery") }}</strong><p>{{ t("noRecoveryBody") }}</p></div></div>
        <label class="pv-check-row"><input v-model="acknowledged" type="checkbox" required /><span>{{ t("lossWarning") }}</span></label>
        <p v-if="createError" class="pv-alert pv-alert-danger" role="alert">{{ createError }}</p>
        <div class="pv-form-actions"><button class="pv-button" type="button" @click="go('welcome')">{{ t("cancel") }}</button><button class="pv-button pv-button-primary" type="submit" :disabled="!canCreate || store.busy === 'create'"><Plus :size="16" />{{ store.busy === "create" ? t("loading") : t("createVault") }}</button></div>
      </form>
    </section>

    <section v-else-if="mode === 'delete'" class="pv-form-view" aria-labelledby="delete-title">
      <button class="pv-button pv-button-ghost pv-back" type="button" @click="mode = 'welcome'"><ArrowLeft :size="16" />{{ t("back") }}</button>
      <form class="pv-form-card" @submit.prevent="submitDelete">
        <p class="pv-eyebrow">{{ t("deleteVault") }}</p>
        <h1 id="delete-title">{{ deleteTarget?.name ?? t("deleteVaultTitle") }}</h1>
        <div class="pv-alert pv-alert-danger"><Trash2 :size="19" /><div><strong>{{ t("deleteVaultTitle") }}</strong><p>{{ t("deleteVaultBody") }}</p></div></div>
        <label class="pv-field"><span>{{ t("vaultPath") }}</span><span class="pv-vault-path-readonly">{{ deleteTarget?.path }}</span></label>
        <div class="pv-segmented" role="group" :aria-label="t('credentialType')"><button type="button" :class="{ active: deleteMode === 'password' }" :aria-pressed="deleteMode === 'password'" @click="deleteMode = 'password'; errorCategory = ''">{{ t("password") }}</button><button type="button" :class="{ active: deleteMode === 'recovery' }" :aria-pressed="deleteMode === 'recovery'" :disabled="deletingUnlocked" :title="deletingUnlocked ? t('deleteUnlockedPasswordOnly') : undefined" @click="deleteMode = 'recovery'; errorCategory = ''">{{ t("recoveryCode") }}</button></div>
        <label v-if="deleteMode === 'password'" class="pv-field"><span>{{ t("password") }}</span><input v-model="deletePassword" type="password" autocomplete="current-password" required /></label>
        <label v-else class="pv-field"><span>{{ t("recoveryCode") }}</span><input v-model="deleteRecovery" autocomplete="off" spellcheck="false" required /></label>
        <label class="pv-check-row"><input v-model="deleteAcknowledged" type="checkbox" required /><span>{{ t("deleteWarning") }}</span></label>
        <p v-if="errorCategory && errorCategoryKey(errorCategory) !== 'errorTitle'" class="pv-alert pv-alert-danger" role="alert">{{ t(errorCategoryKey(errorCategory)) }}</p>
        <div class="pv-form-actions"><button class="pv-button" type="button" @click="mode = 'welcome'">{{ t("cancel") }}</button><button class="pv-button pv-button-danger" type="submit" :disabled="!deleteAcknowledged || (!deletePassword && !deleteRecovery) || store.busy === 'delete'"><Trash2 :size="16" />{{ store.busy === "delete" ? t("loading") : t("deleteVault") }}</button></div>
      </form>
    </section>

    <section v-else class="pv-form-view" aria-labelledby="single-title">
      <button class="pv-button pv-button-ghost pv-back" type="button" @click="go('welcome')"><ArrowLeft :size="16" />{{ t("back") }}</button>
      <div class="pv-form-card"><p class="pv-eyebrow">Private Vault 1.0</p><h1 id="single-title">{{ t("singleFileTool") }}</h1><p>{{ t("singleFileBody") }}</p><button class="pv-button pv-button-primary" type="button" @click="emit('single-file')"><FileKey2 :size="17" />{{ t("continue") }}</button></div>
    </section>

    <!-- 管理保险箱弹层（替代原列表卡片菜单：解锁/删除/从列表移除） -->
    <div v-if="manageOpen" class="pv-modal-overlay" role="presentation" @click.self="manageOpen = false">
      <section class="pv-modal pv-manage-modal" role="dialog" aria-modal="true" aria-labelledby="manage-title">
        <header class="pv-modal-head"><span class="pv-modal-icon"><LockKeyhole :size="18" /></span><div class="pv-modal-heading"><h2 id="manage-title">{{ t("manageVaults") }}</h2><p>{{ t("vaultListBody") }}</p></div></header>
        <div class="pv-modal-body">
          <div v-if="!props.registry.length" class="pv-manage-empty">{{ t("emptyVaultListBody") }}</div>
          <div v-else class="pv-vault-list pv-manage-list">
            <div v-for="entry in props.registry" :key="entry.path" class="pv-vault-card">
              <button class="pv-vault-card-main" type="button" @click="manageUnlock(entry)">
                <span class="pv-vault-card-icon"><LockKeyhole :size="18" /></span>
                <span class="pv-vault-card-text">
                  <strong>{{ entry.name }}</strong>
                  <small :title="entry.path">{{ entry.path }}</small>
                  <small>{{ t("lastUsed", { time: formatTime(entry.lastUsedAt) }) }} · {{ t("created", { time: formatTime(entry.createdAt) }) }}</small>
                </span>
                <ChevronRight :size="16" />
              </button>
              <div class="pv-vault-card-menu">
                <button class="pv-icon-button" type="button" :aria-label="t('moreActions')" :aria-expanded="openMenuPath === entry.path" @click="openMenuPath = openMenuPath === entry.path ? null : entry.path"><MoreHorizontal :size="16" /></button>
                <div v-if="openMenuPath === entry.path" class="pv-vault-card-menu-pop">
                  <button type="button" @click="openMenuPath = null; manageUnlock(entry)"><UnlockKeyhole :size="14" />{{ t("unlock") }}</button>
                  <button type="button" @click="openMenuPath = null; startDelete(entry)"><Trash2 :size="14" />{{ t("deleteVault") }}</button>
                  <button type="button" @click="openMenuPath = null; confirmRemove(entry)"><X :size="14" />{{ t("removeFromList") }}</button>
                </div>
              </div>
            </div>
          </div>
        </div>
        <footer class="pv-modal-actions"><button class="pv-button" type="button" @click="manageOpen = false">{{ t("close") }}</button></footer>
      </section>
    </div>

    <!-- 外观菜单已整合进右下角 pv-door-menu（ADR-0023） -->
  </main>
</template>
