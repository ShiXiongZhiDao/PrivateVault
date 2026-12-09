<script setup lang="ts">
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
  ArrowLeft, Check, ChevronLeft, ChevronRight, CircleAlert,
  FileText, LoaderCircle, LockKeyhole, Maximize2, Minimize2, Minus, Music2, Pause, Play,
  Plus, RotateCw, Settings2, SkipBack, SkipForward, Volume2, VolumeX, X,
} from "@lucide/vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SelectMenu from "../../components/ui/SelectMenu.vue";
import { isTauriAvailable } from "../api";
import { managerLocale, useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { formatBytes, formatDate, formatDuration, readerKind } from "../utils/assets";
import { loadDocument, type DocumentModel } from "../utils/documents";
import { openPdf, type PdfDocument, type PdfPage } from "../utils/pdfjs";
import { broadcastPreference, listenPreferences, writeStored } from "../utils/preferences";
import NovelReader from "./NovelReader.vue";
import type { Asset, ReaderTicket } from "../types";

const props = defineProps<{ asset: Asset; preview?: boolean; viewer?: boolean; previewTicket?: ReaderTicket | null; canStepPrev?: boolean; canStepNext?: boolean }>();
const emit = defineEmits<{ close: []; step: [delta: number] }>();
const store = useManagerStore();
const t = useManagerI18n();
const kind = computed(() => readerKind(props.asset));
const isNovel = computed(() => kind.value === "text" || kind.value === "epub");
const locale = computed(() => managerLocale.value === "zh" ? "zh-CN" : "en-US");
const ticket = computed(() => props.previewTicket ?? store.readerTicket);
/**
 * 阅读器承载形态（ADR-0028）：`viewer` = 独立查看器窗口（一对一绑定资产、禁步进、F11 只作用本窗）；
 * `preview` = QuickView/Inspector 只读副本（可步进但不写进度、不改全屏）；`main` = 主窗口阅读器。
 * 用单一派生值替代 preview/viewer 两个布尔的组合判断，避免出现含义不明的第三/第四种组合。
 */
type ReaderSurface = "viewer" | "preview" | "main";
const surface = computed<ReaderSurface>(() => props.viewer ? "viewer" : props.preview ? "preview" : "main");
const error = ref("");
const loading = ref(false);
const stage = ref<HTMLElement | null>(null);
const imageFrame = ref<HTMLElement | null>(null);
const imageElement = ref<HTMLImageElement | null>(null);
const imagePan = ref<HTMLElement | null>(null);
const imageZoom = ref(1);
const imageNatural = ref({ width: 0, height: 0 });
const imageLayout = ref({ width: 0, height: 0 });
const imageOffset = ref({ x: 0, y: 0 });
const imageRotation = ref(0);
const imageDragging = ref(false);
const imageFullscreen = ref(false);
const imageChromeVisible = ref(false);
const imageSettingsOpen = ref(false);
const imageZoomHintVisible = ref(false);
const imageZoomHintKey = ref(0);
const imageHoverSide = ref<"" | "prev" | "next">("");
let imageDrag: { pointerId: number; x: number; y: number; offsetX: number; offsetY: number } | null = null;

type ImageWheelAction = "switch" | "zoom" | "none";
type ImageWheelDirection = "standard" | "reverse";
interface ImageReaderSettings { wheelAction: ImageWheelAction; zoomStep: number; wheelDirection: ImageWheelDirection }
const IMAGE_SETTINGS_KEY = "privatevault.reader.image";
const DEFAULT_IMAGE_SETTINGS: ImageReaderSettings = { wheelAction: "switch", zoomStep: 10, wheelDirection: "standard" };
function loadImageSettings(): ImageReaderSettings {
  try {
    const saved = JSON.parse(localStorage.getItem(IMAGE_SETTINGS_KEY) ?? "null") as Partial<ImageReaderSettings> | null;
    return loadImageSettingsFrom(saved);
  } catch { /* Non-sensitive preferences fall back to defaults. */ }
  return { ...DEFAULT_IMAGE_SETTINGS };
}
function loadImageSettingsFrom(saved: unknown): ImageReaderSettings {
  const value = saved as Partial<ImageReaderSettings> | null;
  if (value) {
    return {
      wheelAction: ["switch", "zoom", "none"].includes(value.wheelAction ?? "") ? value.wheelAction as ImageWheelAction : DEFAULT_IMAGE_SETTINGS.wheelAction,
      zoomStep: [5, 10, 15].includes(Number(value.zoomStep)) ? Number(value.zoomStep) : DEFAULT_IMAGE_SETTINGS.zoomStep,
      wheelDirection: ["standard", "reverse"].includes(value.wheelDirection ?? "") ? value.wheelDirection as ImageWheelDirection : DEFAULT_IMAGE_SETTINGS.wheelDirection,
    };
  }
  return { ...DEFAULT_IMAGE_SETTINGS };
}
const imageSettings = ref<ImageReaderSettings>(loadImageSettings());
watch(imageSettings, (value) => {
  writeStored(IMAGE_SETTINGS_KEY, value);
  broadcastPreference(IMAGE_SETTINGS_KEY, JSON.stringify(value));
}, { deep: true });
const wheelActionOptions = computed(() => [
  { value: "switch", label: t.value("wheelSwitch") },
  { value: "zoom", label: t.value("wheelZoom") },
  { value: "none", label: t.value("wheelNone") },
]);
const zoomStepOptions = [5, 10, 15].map((value) => ({ value, label: `${value}%` }));
const wheelDirectionOptions = computed(() => [
  { value: "standard", label: t.value("wheelStandard") },
  { value: "reverse", label: t.value("wheelReverse") },
]);
let imageWheelAccumulator = 0;
let lastImageStepAt = 0;
let lastImageZoomAt = 0;
let imageZoomHintTimer: number | undefined;
let imageChromeTimer: number | undefined;
let imageTap: { x: number; y: number; time: number } | null = null;
let imageTapMoved = false;
let lastImageTapAt = 0;
let imagePanObserver: ResizeObserver | undefined;
let imageFullscreenPending = false;
let imageMounted = true;
const pdfDocument = shallowRef<PdfDocument | null>(null);
const pdfPageNumber = ref(1);
const pdfPageCount = ref(0);
const pdfRotation = ref(0);
const pdfZoom = ref(1);
const pdfCanvas = ref<HTMLCanvasElement | null>(null);
const pdfPage = shallowRef<PdfPage | null>(null);
let renderTask: { cancel: () => void; promise: Promise<void> } | null = null;
const documentModel = shallowRef<DocumentModel | null>(null);
const documentIndex = ref(0);
const documentUrl = ref("");
const comicRtl = ref(false);
const mediaElement = ref<HTMLMediaElement | null>(null);
const mediaTime = ref(0);
const mediaDuration = ref(0);
const mediaError = ref(false);
const mediaPlaying = ref(false);
let saveTimer: number | undefined;

// ADR-0034：音频音量/静音/倍速是本机设备偏好，与视频的 video-player.json 互相独立。
const AUDIO_PREFERENCE_KEY = "privatevault.reader.audio";
const AUDIO_RATES = [0.5, 0.75, 1, 1.25, 1.5, 2];
interface AudioPreference { volume: number; muted: boolean; rate: number }
const DEFAULT_AUDIO_PREFERENCE: AudioPreference = { volume: 1, muted: false, rate: 1 };
function loadAudioPreferenceFrom(saved: unknown): AudioPreference {
  const value = saved as Partial<AudioPreference> | null;
  const volume = typeof value?.volume === "number" && Number.isFinite(value.volume) ? value.volume : DEFAULT_AUDIO_PREFERENCE.volume;
  const rate = typeof value?.rate === "number" && Number.isFinite(value.rate) ? value.rate : DEFAULT_AUDIO_PREFERENCE.rate;
  return {
    volume: volume >= 0 && volume <= 1 ? volume : DEFAULT_AUDIO_PREFERENCE.volume,
    muted: typeof value?.muted === "boolean" ? value.muted : DEFAULT_AUDIO_PREFERENCE.muted,
    rate: AUDIO_RATES.includes(rate) ? rate : DEFAULT_AUDIO_PREFERENCE.rate,
  };
}
function loadAudioPreference(): AudioPreference {
  try {
    return loadAudioPreferenceFrom(JSON.parse(localStorage.getItem(AUDIO_PREFERENCE_KEY) ?? "null"));
  } catch { /* 损坏的偏好回退默认（100 / 未静音 / 1.0×）。 */ }
  return { ...DEFAULT_AUDIO_PREFERENCE };
}
const loadedAudioPreference = loadAudioPreference();
const audioVolume = ref(loadedAudioPreference.volume);
const audioMuted = ref(loadedAudioPreference.muted);
const audioRate = ref(loadedAudioPreference.rate);
const audioSpeedOpen = ref(false);
/** ADR-0034：音频偏好是三个独立状态的派生值，写入本机偏好只在下面一处汇总。 */
const audioPreference = computed<AudioPreference>(() => ({ volume: audioVolume.value, muted: audioMuted.value, rate: audioRate.value }));
/** ADR-0034：拖动进度条期间只显示目标时间，松手才跳转并落库。 */
const mediaDragging = ref(false);
const mediaDragTime = ref(0);
const mediaDisplayTime = computed(() => (mediaDragging.value ? mediaDragTime.value : mediaTime.value));
// 与视频控制条 format_speed 同口径：整数档显示一位小数（1.0×/2.0×），非整数档去掉尾零（0.75×/1.25×）。
const audioRateLabel = computed(() => {
  const rate = audioRate.value;
  return Number.isInteger(rate) ? `${rate.toFixed(1)}×` : `${rate.toFixed(2).replace(/0+$/, "").replace(/\.$/, "")}×`;
});
function applyAudioPreference() {
  const element = mediaElement.value;
  if (!element) return;
  // 音量 0 自动按静音处理，但音量值本身保留，便于滑块回拉。
  element.volume = audioVolume.value;
  element.muted = audioMuted.value || audioVolume.value === 0;
  element.playbackRate = audioRate.value;
}
// ADR-0034：音量/静音/倍速任一变化时立即作用到引擎；写入本机偏好做微批处理，
// 避免拖动音量时每个 input 帧都同步写一次 localStorage。
let audioPreferenceSaveTimer: number | undefined;
watch(audioPreference, (value) => {
  applyAudioPreference();
  window.clearTimeout(audioPreferenceSaveTimer);
  audioPreferenceSaveTimer = window.setTimeout(() => writeStored(AUDIO_PREFERENCE_KEY, value), 150);
});
function setAudioVolume(next: number) {
  audioVolume.value = Math.max(0, Math.min(1, next));
  if (audioVolume.value > 0) audioMuted.value = false;
}
function onVolumeInput(event: Event) {
  setAudioVolume(Number((event.target as HTMLInputElement).value));
}
function toggleAudioMute() {
  if (audioVolume.value === 0) { audioVolume.value = 1; audioMuted.value = false; return; }
  audioMuted.value = !audioMuted.value;
}
function setAudioRate(next: number) {
  audioRate.value = AUDIO_RATES.includes(next) ? next : 1;
}
function stepAudioRate(delta: number) {
  const index = AUDIO_RATES.indexOf(audioRate.value);
  const base = index >= 0 ? index : AUDIO_RATES.indexOf(1);
  setAudioRate(AUDIO_RATES[Math.max(0, Math.min(AUDIO_RATES.length - 1, base + delta))]);
}
function beginMediaDrag() {
  mediaDragging.value = true;
  mediaDragTime.value = mediaTime.value;
}
function applyMediaTime(value: number) {
  // 拖动/键盘调整统一在这里夹紧并作用到引擎，避免两处重复 clamp + currentTime。
  const target = Math.max(0, Math.min(mediaDuration.value, value));
  if (mediaElement.value) mediaElement.value.currentTime = target;
  mediaTime.value = target;
  return target;
}
function moveMediaDrag(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  if (mediaDragging.value) {
    // ADR-0034：拖动中只更新显示时间，不写进度、不跳转。
    mediaDragTime.value = value;
    return;
  }
  // 键盘操作滑块只有 input：实时跳转但不落库（落库交给 change / 松手）。
  applyMediaTime(value);
}
function endMediaDrag(event: Event) {
  mediaDragging.value = false;
  // ADR-0034：松手（或键盘松开）才跳转并保存进度。
  const target = applyMediaTime(Number((event.target as HTMLInputElement).value));
  progressJson({ type: kind.value, currentTime: target });
  void persist();
}

function cleanupResources() {
  renderTask?.cancel();
  renderTask = null;
  pdfPage.value?.cleanup();
  pdfPage.value = null;
  const previousPdf = pdfDocument.value;
  pdfDocument.value = null;
  if (previousPdf && typeof previousPdf.destroy === "function") void previousPdf.destroy();
  else if (previousPdf && typeof previousPdf.cleanup === "function") previousPdf.cleanup();
  documentModel.value?.dispose();
  documentModel.value = null;
  documentUrl.value = "";
}

function parseProgress<T extends Record<string, unknown>>(): Partial<T> {
  try { return JSON.parse(store.readerProgress) as Partial<T>; } catch { return {}; }
}
function progressJson(value: Record<string, unknown>) {
  store.updateReaderProgress(JSON.stringify({ v: 1, ...value }));
}
async function persist() { await store.persistReaderProgress(); }

async function loadPdf() {
  if (!ticket.value) return;
  loading.value = true; error.value = "";
  try {
    const saved = parseProgress<{ page?: number; rotation?: number; zoom?: number }>();
    pdfDocument.value = markRaw(await openPdf(ticket.value));
    pdfPageCount.value = pdfDocument.value.numPages;
    pdfPageNumber.value = Math.max(1, Math.min(pdfPageCount.value, saved.page ?? 1));
    pdfRotation.value = saved.rotation ?? 0;
    pdfZoom.value = saved.zoom ?? 1;
  } catch (cause) { error.value = String(cause); } finally {
    loading.value = false;
    await nextTick();
    await renderPdf();
  }
}
async function renderPdf() {
  if (!pdfDocument.value || !pdfCanvas.value || loading.value) return;
  renderTask?.cancel();
  try {
    const page = await pdfDocument.value.getPage(pdfPageNumber.value);
    pdfPage.value = markRaw(page);
    const ratio = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    const viewport = page.getViewport({ scale: pdfZoom.value * ratio, rotation: pdfRotation.value });
    const canvas = pdfCanvas.value;
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    canvas.style.width = `${viewport.width / ratio}px`;
    canvas.style.height = `${viewport.height / ratio}px`;
    const context = canvas.getContext("2d", { alpha: false });
    if (!context) throw new Error("Canvas unavailable");
    renderTask = page.render({ canvasContext: context, viewport });
    await renderTask.promise;
    progressJson({ type: "pdf", page: pdfPageNumber.value, rotation: pdfRotation.value, zoom: pdfZoom.value });
  } catch (cause) {
    if (!(cause instanceof DOMException && cause.name === "AbortError")) error.value = String(cause);
  }
}
function changePdfPage(delta: number) { pdfPageNumber.value = Math.max(1, Math.min(pdfPageCount.value, pdfPageNumber.value + delta)); }
function fitPdf() {
  if (!pdfPage.value || !stage.value) return;
  const base = pdfPage.value.getViewport({ scale: 1, rotation: pdfRotation.value });
  pdfZoom.value = Math.max(0.25, Math.min(3, (stage.value.clientWidth - 48) / base.width));
}

async function loadReaderDocument() {
  if (!ticket.value || kind.value !== "cbz") return;
  loading.value = true; error.value = "";
  documentModel.value?.dispose();
  documentModel.value = null;
  try {
    const model = await loadDocument(ticket.value);
    documentModel.value = model;
    const saved = parseProgress<{ page?: number; rtl?: boolean }>();
    const count = model.pages?.length ?? 0;
    documentIndex.value = Math.max(0, Math.min(count - 1, saved.page ?? 0));
    comicRtl.value = saved.rtl ?? false;
    await showDocumentPage();
  } catch (cause) { error.value = String(cause); } finally { loading.value = false; }
}
async function showDocumentPage() {
  const model = documentModel.value;
  if (!model) return;
  const path = model.pages?.[documentIndex.value];
  documentUrl.value = path ? String(await model.resolveUrl(path)) : "";
  progressJson({ type: "cbz", page: documentIndex.value, rtl: comicRtl.value });
  const next = model.pages?.[documentIndex.value + 1];
  if (next) void model.resolveUrl(next);
}
function changeDocument(delta: number) {
  const count = documentModel.value?.pages?.length ?? 0;
  documentIndex.value = Math.max(0, Math.min(count - 1, documentIndex.value + delta));
  void showDocumentPage();
}
function documentCount() { return documentModel.value?.pages?.length ?? 0; }

function restoreMedia() {
  const saved = parseProgress<{ currentTime?: number }>();
  if (mediaElement.value && Number.isFinite(saved.currentTime)) mediaElement.value.currentTime = Math.max(0, saved.currentTime ?? 0);
  applyAudioPreference();
}
function updateMedia() {
  if (!mediaElement.value) return;
  mediaTime.value = mediaElement.value.currentTime;
  mediaDuration.value = Number.isFinite(mediaElement.value.duration) ? mediaElement.value.duration : 0;
  progressJson({ type: kind.value, currentTime: mediaTime.value });
}
async function toggleMedia() {
  if (!mediaElement.value) return;
  if (mediaElement.value.paused) await mediaElement.value.play(); else mediaElement.value.pause();
}
function seekMedia(delta: number) { if (mediaElement.value) mediaElement.value.currentTime = Math.max(0, Math.min(mediaDuration.value, mediaTime.value + delta)); }
const imageSequence = computed(() => store.assets.filter((asset) => readerKind(asset) === "image"));
const imageIndex = computed(() => imageSequence.value.findIndex((asset) => asset.id === props.asset.id));
// ADR-0028：独立查看器窗口与资产一对一绑定，禁用上一份/下一份步进。
const canPreviousImage = computed(() => {
  if (surface.value === "viewer") return false;
  if (surface.value === "preview") return props.canStepPrev !== false;
  return imageIndex.value > 0;
});
const canNextImage = computed(() => {
  if (surface.value === "viewer") return false;
  if (surface.value === "preview") return props.canStepNext !== false;
  return imageIndex.value >= 0 && imageIndex.value < imageSequence.value.length - 1;
});
const imageStyle = computed(() => ({
  width: `${imageLayout.value.width}px`,
  height: `${imageLayout.value.height}px`,
  transform: `translate(-50%, -50%) rotate(${imageRotation.value}deg)`,
}));
const imageBoxStyle = computed(() => {
  const rotated = imageRotation.value % 180 !== 0;
  return {
    width: `${rotated ? imageLayout.value.height : imageLayout.value.width}px`,
    height: `${rotated ? imageLayout.value.width : imageLayout.value.height}px`,
    transform: `translate(calc(-50% + ${imageOffset.value.x}px), calc(-50% + ${imageOffset.value.y}px))`,
  };
});

function clampImageZoom(value: number): number {
  return Math.max(0.25, Math.min(8, Math.round(value * 1000) / 1000));
}
function applyImageLayout() {
  const pan = imagePan.value;
  const natural = imageNatural.value;
  if (!pan || !natural.width || !natural.height) {
    imageLayout.value = { width: 0, height: 0 };
    return;
  }
  const available = Math.max(1, pan.clientWidth - 48);
  const width = Math.min(available, natural.width) * imageZoom.value;
  imageLayout.value = { width, height: width * natural.height / natural.width };
}
function clampImageOffset(offset: { x: number; y: number }) {
  const pan = imagePan.value;
  if (!pan) return offset;
  const rotated = imageRotation.value % 180 !== 0;
  const boxWidth = rotated ? imageLayout.value.height : imageLayout.value.width;
  const boxHeight = rotated ? imageLayout.value.width : imageLayout.value.height;
  const limitX = Math.max(0, pan.clientWidth / 2 + boxWidth / 2 - 48);
  const limitY = Math.max(0, pan.clientHeight / 2 + boxHeight / 2 - 48);
  return {
    x: Math.max(-limitX, Math.min(limitX, offset.x)),
    y: Math.max(-limitY, Math.min(limitY, offset.y)),
  };
}
function revealImageZoomHint() {
  imageZoomHintVisible.value = true;
  imageZoomHintKey.value += 1;
  window.clearTimeout(imageZoomHintTimer);
  imageZoomHintTimer = window.setTimeout(() => { imageZoomHintVisible.value = false; }, 900);
}
function setImageZoom(next: number) {
  const target = clampImageZoom(next);
  if (Math.abs(target - imageZoom.value) < 0.001) return;
  const factor = target / imageZoom.value;
  imageZoom.value = target;
  applyImageLayout();
  imageOffset.value = clampImageOffset({ x: imageOffset.value.x * factor, y: imageOffset.value.y * factor });
  revealImageZoomHint();
}
function resetImageOffset() {
  imageOffset.value = { x: 0, y: 0 };
}
function imageLoaded() {
  if (imageElement.value) imageNatural.value = { width: imageElement.value.naturalWidth, height: imageElement.value.naturalHeight };
  imageDragging.value = false;
  imageDrag = null;
  imageTap = null;
  applyImageLayout();
  resetImageOffset();
}
function rotateImage() {
  imageRotation.value = (imageRotation.value + 90) % 360;
  imageZoom.value = 1;
  imageZoomHintVisible.value = false;
  window.clearTimeout(imageZoomHintTimer);
  applyImageLayout();
  resetImageOffset();
}
async function stepImage(delta: -1 | 1) {
  if (surface.value === "viewer") return;
  if (surface.value === "preview") { emit("step", delta); return; }
  await store.stepReader(delta);
}
function showImageChrome() {
  if (!imageFullscreen.value) return;
  window.clearTimeout(imageChromeTimer);
  imageChromeVisible.value = true;
}
function scheduleImageChromeHide() {
  if (!imageFullscreen.value || imageSettingsOpen.value) return;
  window.clearTimeout(imageChromeTimer);
  imageChromeTimer = window.setTimeout(() => { imageChromeVisible.value = false; }, 700);
}
function onImageFramePointerMove(event: PointerEvent) {
  const frame = imageFrame.value;
  if (!frame) return;
  const rect = frame.getBoundingClientRect();
  const x = event.clientX - rect.left;
  const zone = Math.max(140, rect.width * 0.22);
  imageHoverSide.value = x <= zone && canPreviousImage.value ? "prev" : x >= rect.width - zone && canNextImage.value ? "next" : "";
  if (!imageFullscreen.value) return;
  if (event.clientY - rect.top <= 64 || imageSettingsOpen.value) showImageChrome();
  else scheduleImageChromeHide();
}
function onImageFramePointerLeave() {
  imageHoverSide.value = "";
  scheduleImageChromeHide();
}
function onImageWheel(event: WheelEvent) {
  const settings = imageSettings.value;
  const ctrlZoom = event.ctrlKey || event.metaKey;
  if (!ctrlZoom && settings.wheelAction === "none") return;
  if (event.deltaY === 0) return;
  const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 100 : 1;
  const delta = event.deltaY * unit;
  const now = performance.now();
  if (ctrlZoom || settings.wheelAction === "zoom") {
    if (now - lastImageZoomAt < 80) return;
    lastImageZoomAt = now;
    const factor = 1 + settings.zoomStep / 100;
    const zoomIn = settings.wheelDirection === "standard" ? delta < 0 : delta > 0;
    setImageZoom(imageZoom.value * (zoomIn ? factor : 1 / factor));
    return;
  }
  if (now - lastImageStepAt < 250) { imageWheelAccumulator = 0; return; }
  if (Math.sign(delta) !== Math.sign(imageWheelAccumulator)) imageWheelAccumulator = 0;
  imageWheelAccumulator += delta;
  if (Math.abs(imageWheelAccumulator) < 40) return;
  const forward = imageWheelAccumulator > 0;
  imageWheelAccumulator = 0;
  lastImageStepAt = now;
  const direction = settings.wheelDirection === "standard" ? (forward ? 1 : -1) : (forward ? -1 : 1);
  void stepImage(direction);
}
function onImagePointerDown(event: PointerEvent) {
  if (event.button !== 0) return;
  const pan = imagePan.value;
  if (!pan) return;
  imageTap = { x: event.clientX, y: event.clientY, time: performance.now() };
  imageTapMoved = false;
  imageDragging.value = true;
  imageDrag = { pointerId: event.pointerId, x: event.clientX, y: event.clientY, offsetX: imageOffset.value.x, offsetY: imageOffset.value.y };
  pan.setPointerCapture(event.pointerId);
  event.preventDefault();
}
function onImagePointerMove(event: PointerEvent) {
  if (imageTap && (Math.abs(event.clientX - imageTap.x) > 4 || Math.abs(event.clientY - imageTap.y) > 4)) imageTapMoved = true;
  if (!imageDragging.value || !imageDrag) return;
  const desired = {
    x: imageDrag.offsetX + (event.clientX - imageDrag.x),
    y: imageDrag.offsetY + (event.clientY - imageDrag.y),
  };
  const clamped = clampImageOffset(desired);
  if (clamped.x !== desired.x) { imageDrag.x = event.clientX; imageDrag.offsetX = clamped.x; }
  if (clamped.y !== desired.y) { imageDrag.y = event.clientY; imageDrag.offsetY = clamped.y; }
  imageOffset.value = clamped;
}
function onImagePointerUp(event: PointerEvent) {
  const pan = imagePan.value;
  const tapped = Boolean(imageTap && !imageTapMoved && performance.now() - (imageTap?.time ?? 0) < 500);
  imageTap = null;
  imageTapMoved = false;
  if (pan && imageDrag && pan.hasPointerCapture(event.pointerId)) pan.releasePointerCapture(event.pointerId);
  imageDragging.value = false;
  imageDrag = null;
  if (tapped) handleImageTap();
}
function handleImageTap() {
  if (surface.value === "preview") return;
  const now = performance.now();
  if (now - lastImageTapAt < 400) {
    lastImageTapAt = 0;
    toggleImageFullscreen();
    return;
  }
  lastImageTapAt = now;
}
async function applyNativeFullscreen(next: boolean) {
  try {
    if (isTauriAvailable()) await getCurrentWindow().setFullscreen(next);
    else if (next) await document.documentElement.requestFullscreen();
    else if (document.fullscreenElement) await document.exitFullscreen();
    return true;
  } catch { return false; }
}
async function enterImageFullscreen() {
  // QuickView/Inspector 预览不接管全屏；查看器窗口（surface=viewer）允许本窗全屏。
  if (surface.value === "preview" || imageFullscreen.value || imageFullscreenPending) return;
  imageFullscreenPending = true;
  const applied = await applyNativeFullscreen(true);
  imageFullscreenPending = false;
  if (!imageMounted) {
    if (applied) void applyNativeFullscreen(false);
    return;
  }
  if (!applied) return;
  imageFullscreen.value = true;
  store.setReaderFullscreen(true);
  imageChromeVisible.value = false;
  imageSettingsOpen.value = false;
  imageHoverSide.value = "";
  lastImageTapAt = 0;
  window.clearTimeout(imageChromeTimer);
  void nextTick(applyImageLayout);
}
async function exitImageFullscreen() {
  if (!imageFullscreen.value) return;
  await applyNativeFullscreen(false);
  imageFullscreen.value = false;
  store.setReaderFullscreen(false);
  imageChromeVisible.value = false;
  imageSettingsOpen.value = false;
  lastImageTapAt = 0;
  window.clearTimeout(imageChromeTimer);
  void nextTick(applyImageLayout);
}
function toggleImageFullscreen() {
  if (imageFullscreen.value) void exitImageFullscreen();
  else void enterImageFullscreen();
}
function toggleImageSettings() {
  imageSettingsOpen.value = !imageSettingsOpen.value;
  if (imageSettingsOpen.value) showImageChrome();
  else scheduleImageChromeHide();
}
function resetImageSettings() {
  imageSettings.value = { ...DEFAULT_IMAGE_SETTINGS };
}
function onGlobalPointerDown(event: PointerEvent) {
  const target = event.target as HTMLElement | null;
  // ADR-0034：音频倍速菜单点击外部收起。
  if (audioSpeedOpen.value && !target?.closest(".pv-audio-speed")) audioSpeedOpen.value = false;
  if (!imageSettingsOpen.value) return;
  if (target?.closest(".pv-image-settings, .pv-image-settings-toggle, .ui-select-content")) return;
  imageSettingsOpen.value = false;
}
function onDocumentFullscreenChange() {
  if (isTauriAvailable() || !imageFullscreen.value || document.fullscreenElement) return;
  imageFullscreen.value = false;
  store.setReaderFullscreen(false);
  imageChromeVisible.value = false;
  imageSettingsOpen.value = false;
  void nextTick(applyImageLayout);
}
function closeReader() {
  if (imageFullscreen.value) void exitImageFullscreen();
  emit("close");
}

async function toggleViewerFullscreen() {
  if (!isTauriAvailable()) return;
  try {
    const current = getCurrentWindow();
    const full = await current.isFullscreen();
    await current.setFullscreen(!full);
  } catch { /* Window state is restored on close. */ }
}

async function keydown(event: KeyboardEvent) {
  if (isNovel.value) return;
  const target = event.target as HTMLElement;
  if (surface.value === "viewer" && event.key === "F11") {
    event.preventDefault();
    void toggleViewerFullscreen();
    return;
  }
  if (event.key === "Escape") {
    if (target.matches("input,select,textarea")) return;
    event.preventDefault();
    if (audioSpeedOpen.value) { audioSpeedOpen.value = false; return; }
    if (imageSettingsOpen.value) { imageSettingsOpen.value = false; return; }
    if (kind.value === "image" && imageFullscreen.value) { void exitImageFullscreen(); return; }
    // ADR-0028：查看器窗口中 Esc 先退出窗口全屏，再关闭窗口。
    if (surface.value === "viewer" && isTauriAvailable()) {
      try { if (await getCurrentWindow().isFullscreen()) { await getCurrentWindow().setFullscreen(false); return; } } catch { /* ignore */ }
    }
    emit("close");
    return;
  }
  // ADR-0034：音频快捷键要先于 input/button 过滤，但要尊重控件自身的键盘语义：
  // 焦点在按钮上时把空格/回车留给按钮激活；焦点在音量滑块上时方向键交给滑块调音量，
  // 仅 `[` / `]` / `Backspace` 仍走倍速快捷键。
  const audioOnButton = target.matches("button");
  const audioOnInput = target.matches("input,select,textarea");
  if (kind.value === "audio" && !event.ctrlKey && !event.metaKey && !event.altKey && !audioOnButton) {
    if (!audioOnInput) {
      if (event.key === " ") { event.preventDefault(); void toggleMedia(); return; }
      if (event.key === "ArrowRight") { event.preventDefault(); seekMedia(10); return; }
      if (event.key === "ArrowLeft") { event.preventDefault(); seekMedia(-10); return; }
    }
    // 与视频快捷键一致——`[` / `]` 逐档、`Backspace` 回 1.0×。
    if (event.key === "[") { event.preventDefault(); stepAudioRate(-1); return; }
    if (event.key === "]") { event.preventDefault(); stepAudioRate(1); return; }
    if (event.key === "Backspace") { event.preventDefault(); setAudioRate(1); return; }
  }
  if (audioOnInput) return;
  if (kind.value === "image" && !event.ctrlKey && !event.metaKey && !event.altKey) {
    if (event.key === "f" || event.key === "F") { event.preventDefault(); toggleImageFullscreen(); return; }
    if (event.key === "r" || event.key === "R") { event.preventDefault(); rotateImage(); return; }
  }
  if (target.matches("button")) return;
  if (event.key === "ArrowRight" || event.key === "PageDown") { event.preventDefault(); step(1); }
  if (event.key === "ArrowLeft" || event.key === "PageUp") { event.preventDefault(); step(-1); }
}
function step(delta: number) {
  if (kind.value === "pdf") changePdfPage(delta);
  else if (kind.value === "cbz") changeDocument(comicRtl.value ? -delta : delta);
  else if (kind.value === "image") void stepImage(delta > 0 ? 1 : -1);
}

watch(() => ticket.value?.token, () => {
  cleanupResources();
  imageZoom.value = 1;
  imageRotation.value = 0;
  imageNatural.value = { width: 0, height: 0 };
  imageLayout.value = { width: 0, height: 0 };
  imageOffset.value = { x: 0, y: 0 };
  imageHoverSide.value = "";
  imageWheelAccumulator = 0;
  imageTap = null;
  imageTapMoved = false;
  imageZoomHintVisible.value = false;
  window.clearTimeout(imageZoomHintTimer);
  error.value = ""; mediaError.value = false; mediaPlaying.value = false; mediaTime.value = 0; mediaDuration.value = 0;
  mediaDragging.value = false;
  audioSpeedOpen.value = false;
  if (isNovel.value) return;
  if (kind.value === "pdf") void loadPdf();
  else if (kind.value === "cbz") void loadReaderDocument();
  else if (kind.value === "audio") { progressJson({ type: kind.value, currentTime: 0 }); void nextTick(restoreMedia); }
});
watch([pdfPageNumber, pdfRotation, pdfZoom, loading], () => void renderPdf());
watch(imagePan, (element) => {
  imagePanObserver?.disconnect();
  imagePanObserver = undefined;
  if (!element || typeof ResizeObserver === "undefined") return;
  imagePanObserver = new ResizeObserver(() => applyImageLayout());
  imagePanObserver.observe(element);
});

function onVisibilityChange() {
  if (document.visibilityState === "hidden") void persist();
}
// ADR-0028 第 9/12 条：Windows 下窗口仅失焦仍可见时 visibilityState 不变，
// 需另监听原生 blur 才能确保「失焦即存」落地。
function onWindowBlur() {
  void persist();
}

let unlistenPreferences: (() => void) | undefined;

onMounted(async () => {
  window.addEventListener("keydown", keydown);
  window.addEventListener("pointerdown", onGlobalPointerDown);
  document.addEventListener("fullscreenchange", onDocumentFullscreenChange);
  document.addEventListener("visibilitychange", onVisibilityChange);
  window.addEventListener("blur", onWindowBlur);
  saveTimer = window.setInterval(() => void persist(), 30_000);
  // ADR-0028：图片查看器偏好（滚轮行为/步进/方向）跨窗口实时同步。
  // 广播载荷是 JSON 字符串（见 writeStored 的序列化口径），这里必须先解析再校验。
  // 值相同则跳过赋值：否则 deep watch 会再次 broadcast，形成跨窗口自回显广播环。
  unlistenPreferences = await listenPreferences(({ key, value }) => {
    if (key !== IMAGE_SETTINGS_KEY) return;
    try {
      const next = loadImageSettingsFrom(JSON.parse(value));
      if (JSON.stringify(next) !== JSON.stringify(imageSettings.value)) imageSettings.value = next;
    } catch { /* 非法载荷忽略。 */ }
  });
  if (ticket.value && !isNovel.value) {
    if (kind.value === "pdf") void loadPdf();
    else if (kind.value === "cbz") void loadReaderDocument();
  }
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", keydown);
  window.removeEventListener("pointerdown", onGlobalPointerDown);
  document.removeEventListener("fullscreenchange", onDocumentFullscreenChange);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  window.removeEventListener("blur", onWindowBlur);
  unlistenPreferences?.();
  unlistenPreferences = undefined;
  window.clearInterval(saveTimer);
  window.clearTimeout(imageZoomHintTimer);
  window.clearTimeout(imageChromeTimer);
  imagePanObserver?.disconnect();
  imagePanObserver = undefined;
  imageMounted = false;
  if (imageFullscreen.value || imageFullscreenPending) {
    imageFullscreen.value = false;
    imageFullscreenPending = false;
    store.setReaderFullscreen(false);
    void applyNativeFullscreen(false);
  }
  cleanupResources();
  void persist();
});
</script>

<template>
  <main id="manager-main" class="pv-main pv-reader-main" :class="{ 'is-image': kind === 'image' }" tabindex="-1">
    <NovelReader v-if="isNovel && ticket" :key="ticket.token" :asset="asset" :ticket="ticket" :preview="preview" :viewer="viewer" @close="emit('close')" />
    <div v-else-if="isNovel" class="pv-reader-loading" role="status"><LoaderCircle :size="26" class="pv-spin" />{{ t("loading") }}</div>
    <template v-else>
    <header v-if="kind !== 'image' || !imageFullscreen" class="pv-reader-header" :class="{ 'pv-image-header': kind === 'image' }"><button class="pv-icon-button" type="button" :aria-label="t('back')" @click="closeReader"><ArrowLeft :size="19" /></button><div class="pv-reader-title"><h1>{{ asset.name }}</h1><p>{{ formatBytes(asset.size, locale) }} · {{ formatDate(asset.importedAt, locale) }}</p></div><span v-if="ticket" class="pv-badge pv-badge-success"><LockKeyhole :size="13" />{{ t("encryptedPreview") }}</span><template v-if="kind === 'image'"><button class="pv-icon-button" type="button" :aria-label="t('rotate')" :title="t('rotate')" @click="rotateImage"><RotateCw :size="17" /></button><button v-if="!preview" class="pv-icon-button" type="button" :aria-label="t('fullscreen')" :title="t('fullscreen')" @click="toggleImageFullscreen"><Maximize2 :size="17" /></button><button class="pv-icon-button pv-image-settings-toggle" :class="{ active: imageSettingsOpen }" type="button" :aria-label="t('imageViewerSettings')" :aria-expanded="imageSettingsOpen" :title="t('imageViewerSettings')" @click="toggleImageSettings"><Settings2 :size="17" /></button></template><button class="pv-button pv-button-icon" type="button" :aria-label="viewer ? t('close') : t('lockVault')" @click="viewer ? emit('close') : store.lock()"><X v-if="viewer" :size="17" /><LockKeyhole v-else :size="17" /></button></header>
    <div ref="stage" class="pv-reader-stage" :data-kind="kind">
      <div v-if="loading" class="pv-reader-loading" role="status"><LoaderCircle :size="26" class="pv-spin" />{{ t("loading") }}</div>
      <div v-else-if="error || mediaError" class="pv-reader-error" role="alert"><CircleAlert :size="30" /><h2>{{ kind === 'pdf' || kind === 'cbz' ? t("documentError") : t("mediaError") }}</h2><p>{{ error || (store.isMock ? t("mockMedia") : t("mediaError")) }}</p><button class="pv-button" type="button" @click="emit('close')">{{ t("back") }}</button></div>
      <template v-else-if="kind === 'image' && ticket"><div ref="imageFrame" class="pv-image-frame" @pointermove="onImageFramePointerMove" @pointerleave="onImageFramePointerLeave" @wheel.prevent="onImageWheel"><div ref="imagePan" class="pv-image-pan" :class="{ 'is-dragging': imageDragging }" @pointerdown="onImagePointerDown" @pointermove="onImagePointerMove" @pointerup="onImagePointerUp" @pointercancel="onImagePointerUp"><div class="pv-image-box" :style="imageBoxStyle"><img ref="imageElement" class="pv-reader-image" :style="imageStyle" :src="ticket.streamUrl" :alt="asset.name" draggable="false" @load="imageLoaded" /></div></div><button v-if="canPreviousImage" class="pv-image-arrow is-prev" :class="{ 'is-visible': imageHoverSide === 'prev' }" type="button" :aria-label="t('previousAsset')" :title="t('previousAsset')" @click.stop="stepImage(-1)"><ChevronLeft :size="56" /></button><button v-if="canNextImage" class="pv-image-arrow is-next" :class="{ 'is-visible': imageHoverSide === 'next' }" type="button" :aria-label="t('nextAsset')" :title="t('nextAsset')" @click.stop="stepImage(1)"><ChevronRight :size="56" /></button></div></template>
      <template v-else-if="kind === 'pdf' && ticket"><div class="pv-pdf-wrap"><canvas ref="pdfCanvas" :aria-label="`${asset.name} · ${t('page', { page: pdfPageNumber, pages: pdfPageCount })}`" /></div></template>
      <template v-else-if="kind === 'cbz' && ticket"><div class="pv-comic-layout" :dir="comicRtl ? 'rtl' : 'ltr'"><div class="pv-comic-page"><img v-if="documentUrl" :src="documentUrl" :alt="`${asset.name} · ${documentIndex + 1}`" /><span class="pv-comic-page-number">{{ documentIndex + 1 }} / {{ documentCount() }}</span></div></div></template>
      <template v-else-if="kind === 'audio' && ticket">
        <div class="pv-audio-card">
          <div class="pv-audio-cover">
            <img v-if="ticket.thumbUrl" :src="ticket.thumbUrl" alt="" />
            <Music2 v-else :size="52" />
          </div>
          <div class="pv-audio-meta">
            <h2>{{ asset.name }}</h2>
            <p>{{ formatBytes(asset.size, locale) }} · {{ formatDate(asset.importedAt, locale) }}</p>
          </div>
          <div class="pv-audio-progress">
            <span>{{ formatDuration(mediaDisplayTime) }}</span>
            <input class="pv-audio-range" type="range" min="0" :max="Math.max(0, mediaDuration)" step="0.1" :value="mediaDisplayTime" :aria-label="t('audioProgress')" @pointerdown="beginMediaDrag" @input="moveMediaDrag" @change="endMediaDrag" />
            <span>{{ formatDuration(mediaDuration) }}</span>
          </div>
          <div class="pv-audio-controls">
            <div class="pv-audio-controls-main">
              <button class="pv-icon-button" type="button" :aria-label="t('previous')" :title="t('previous')" @click="seekMedia(-10)"><SkipBack :size="19" /></button>
              <button class="pv-audio-play" type="button" :aria-label="mediaPlaying ? t('pause') : t('play')" @click="toggleMedia"><Pause v-if="mediaPlaying" :size="22" /><Play v-else :size="22" /></button>
              <button class="pv-icon-button" type="button" :aria-label="t('next')" :title="t('next')" @click="seekMedia(10)"><SkipForward :size="19" /></button>
            </div>
            <div class="pv-audio-controls-side">
              <button class="pv-icon-button" type="button" :aria-label="audioMuted || audioVolume === 0 ? t('unmute') : t('mute')" :title="audioMuted || audioVolume === 0 ? t('unmute') : t('mute')" @click="toggleAudioMute"><VolumeX v-if="audioMuted || audioVolume === 0" :size="17" /><Volume2 v-else :size="17" /></button>
              <input class="pv-audio-range is-volume" type="range" min="0" max="1" step="0.01" :value="audioVolume" :aria-label="t('volume')" @input="onVolumeInput" />
              <div class="pv-audio-speed">
                <button class="pv-audio-speed-button" type="button" :aria-label="t('playbackSpeed')" :aria-expanded="audioSpeedOpen" @click="audioSpeedOpen = !audioSpeedOpen">{{ audioRateLabel }}</button>
                <ul v-if="audioSpeedOpen" class="pv-audio-speed-menu" role="listbox" :aria-label="t('playbackSpeed')">
                  <li v-for="rate in AUDIO_RATES" :key="rate" role="option" :aria-selected="rate === audioRate">
                    <button type="button" :class="{ 'is-active': rate === audioRate }" @click="setAudioRate(rate); audioSpeedOpen = false">{{ rate }}×</button>
                  </li>
                </ul>
              </div>
            </div>
          </div>
          <audio ref="mediaElement" class="pv-audio-engine" :src="ticket.streamUrl" preload="metadata" @loadedmetadata="restoreMedia" @timeupdate="updateMedia" @durationchange="updateMedia" @play="mediaPlaying = true" @pause="mediaPlaying = false" @error="mediaError = true" />
        </div>
      </template>
      <div v-else-if="store.readerUnsupported || kind === 'unsupported'" class="pv-reader-error"><CircleAlert :size="32" /><h2>{{ t("unsupported") }}</h2><p>{{ t(store.readerUnsupported || "unsupportedBody") }}</p><p>{{ t("unsupportedBody") }}</p></div>
      <div v-else class="pv-reader-error"><FileText :size="32" /><h2>{{ t("unsupported") }}</h2><p>{{ t("unsupportedBody") }}</p></div>
    </div>
    <div v-if="imageFullscreen && kind === 'image'" class="pv-image-chrome" :class="{ 'is-visible': imageChromeVisible }" :aria-hidden="!imageChromeVisible" :inert="!imageChromeVisible" @pointerenter="showImageChrome" @pointermove="showImageChrome" @pointerleave="scheduleImageChromeHide">
      <div class="pv-reader-title"><h1>{{ asset.name }}</h1><p>{{ formatBytes(asset.size, locale) }} · {{ formatDate(asset.importedAt, locale) }}</p></div>
      <div class="pv-image-chrome-actions">
        <button class="pv-icon-button" type="button" :aria-label="t('rotate')" :title="t('rotate')" @click="rotateImage"><RotateCw :size="18" /></button>
        <button class="pv-icon-button pv-image-settings-toggle" :class="{ active: imageSettingsOpen }" type="button" :aria-label="t('imageViewerSettings')" :aria-expanded="imageSettingsOpen" :title="t('imageViewerSettings')" @click="toggleImageSettings"><Settings2 :size="18" /></button>
        <button class="pv-icon-button" type="button" :aria-label="t('exitFullscreen')" :title="t('exitFullscreen')" @click="exitImageFullscreen"><Minimize2 :size="18" /></button>
      </div>
    </div>
    <aside v-if="imageSettingsOpen && kind === 'image' && (!preview || viewer)" class="pv-image-settings" role="dialog" :aria-label="t('imageViewerSettings')">
      <h2>{{ t("imageViewerSettings") }}</h2>
      <label><span>{{ t("wheelBehavior") }}</span><SelectMenu :model-value="imageSettings.wheelAction" :options="wheelActionOptions" :aria-label="t('wheelBehavior')" @update:model-value="imageSettings.wheelAction = $event as ImageWheelAction" /></label>
      <label><span>{{ t("zoomStepLabel") }}</span><SelectMenu :model-value="imageSettings.zoomStep" :options="zoomStepOptions" :aria-label="t('zoomStepLabel')" @update:model-value="imageSettings.zoomStep = Number($event)" /></label>
      <label><span>{{ t("wheelDirectionLabel") }}</span><SelectMenu :model-value="imageSettings.wheelDirection" :options="wheelDirectionOptions" :aria-label="t('wheelDirectionLabel')" @update:model-value="imageSettings.wheelDirection = $event as ImageWheelDirection" /></label>
      <small>{{ t("wheelCtrlHint") }}</small>
      <div class="pv-image-settings-actions"><button class="pv-button pv-button-sm" type="button" @click="resetImageSettings">{{ t("restoreDefaults") }}</button></div>
    </aside>
    <div v-if="imageZoomHintVisible && kind === 'image'" :key="imageZoomHintKey" class="pv-image-zoom-hint">{{ Math.round(imageZoom * 100) }}%</div>
    <footer v-if="kind !== 'image' && kind !== 'audio' && !loading && !error && !mediaError" class="pv-reader-bottom">
      <span v-if="store.progressSavedAt" class="pv-progress-saved"><Check :size="13" />{{ t("progressSaved") }}</span><span class="pv-spacer" />
      <template v-if="kind === 'pdf'"><button class="pv-icon-button" type="button" :aria-label="t('previous')" @click="changePdfPage(-1)"><ChevronLeft :size="18" /></button><span>{{ t("page", { page: pdfPageNumber, pages: pdfPageCount }) }}</span><button class="pv-icon-button" type="button" :aria-label="t('next')" @click="changePdfPage(1)"><ChevronRight :size="18" /></button><button class="pv-icon-button" type="button" :aria-label="t('rotate')" @click="pdfRotation = (pdfRotation + 90) % 360"><RotateCw :size="16" /></button><button class="pv-icon-button" type="button" :aria-label="t('zoomOut')" @click="pdfZoom = Math.max(0.25, pdfZoom - 0.25)"><Minus :size="16" /></button><span class="pv-zoom-value">{{ Math.round(pdfZoom * 100) }}%</span><button class="pv-icon-button" type="button" :aria-label="t('zoomIn')" @click="pdfZoom = Math.min(4, pdfZoom + 0.25)"><Plus :size="16" /></button><button class="pv-button pv-button-sm" type="button" @click="fitPdf">{{ t("fit") }}</button></template>
      <template v-else-if="kind === 'cbz'"><button class="pv-button pv-button-sm" type="button" @click="comicRtl = !comicRtl; showDocumentPage()">{{ comicRtl ? t("rtl") : t("ltr") }}</button><button class="pv-icon-button" type="button" :aria-label="t('previous')" @click="step(-1)"><ChevronLeft :size="18" /></button><span>{{ t("page", { page: documentIndex + 1, pages: documentCount() }) }}</span><button class="pv-icon-button" type="button" :aria-label="t('next')" @click="step(1)"><ChevronRight :size="18" /></button></template>
    </footer>
    </template>
  </main>
</template>
