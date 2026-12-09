<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
  ArrowLeft, Bookmark, ChevronLeft, ChevronRight, CircleAlert,
  LoaderCircle, LockKeyhole, Maximize2, Minimize2, Pin, PinOff, Search, Trash2, X,
} from "@lucide/vue";
import type { Book, Rendition } from "epubjs";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SelectMenu from "../../components/ui/SelectMenu.vue";
import { errorMessage, isTauriAvailable, managerApi } from "../api";
import { useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import type { Asset, ReaderTicket, TextEncoding, TextPreview } from "../types";
import { extensionOf } from "../utils/assets";
import { broadcastPreference, listenPreferences, writeStored } from "../utils/preferences";
import { ZipArchive } from "../utils/zip";
import {
  MAX_SMART_PARAGRAPHS, estimateCharsPerPage, estimatedPageStarts, estimatedTotalPages,
  parseNovel, reflowParagraphs, scrollWindowAround, splitLines,
  type NovelChapter, type TextMode, type TextWidth,
} from "../utils/novel";

const props = defineProps<{ asset: Asset; ticket: ReaderTicket; preview?: boolean; viewer?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const store = useManagerStore();
const t = useManagerI18n();
function isCurrentSession() {
  return store.readerAsset?.id === props.asset.id && store.readerTicket?.token === props.ticket.token;
}

type NovelTheme = "night" | "warm" | "paper";
type Panel = "search" | "bookmarks";
type ReaderMode = "paged" | "scroll";
type PageSpread = "single" | "double";
type FontFamily = "system" | "serif" | "sans" | "kai";
// Compact encrypted progress keys: c=chapter, r=ratio, f=cfi, p=percent, l=label.
interface StoredBookmark { c?: number; r?: number; f?: string; p?: number; l?: string }
interface NovelProgress extends Record<string, unknown> {
  type?: string;
  encoding?: TextEncoding;
  fontSize?: number;
  lineHeight?: number;
  textMode?: TextMode;
  textWidth?: TextWidth;
  chapter?: number;
  ratio?: number;
  scrollTop?: number;
  cfi?: string;
  percentage?: number;
  bookmarks?: StoredBookmark[];
}
interface SearchHit {
  label: string;
  before: string;
  match: string;
  after: string;
  chapter?: number;
  section?: number;
  hit?: number;
  cfi?: string;
}
interface TextSegment { text: string; hit?: number }
interface TocRow { label: string; href: string; level: number }
interface ThemeTokens {
  paper: string; surface: string; ink: string; secondary: string;
  border: string; accent: string; hit: string;
}

const themeTokens: Record<NovelTheme, ThemeTokens> = {
  night: { paper: "#1b181c", surface: "#241f24", ink: "#eee7eb", secondary: "#beb3ba", border: "#3d373e", accent: "#96cec0", hit: "rgba(150, 206, 192, .28)" },
  warm: { paper: "#f2e8d5", surface: "#faf2e2", ink: "#302c2b", secondary: "#686166", border: "#dcd0bc", accent: "#52756b", hit: "rgba(82, 117, 107, .18)" },
  paper: { paper: "#fffcf8", surface: "#fffefa", ink: "#302c2b", secondary: "#70686b", border: "#ded8d5", accent: "#52756b", hit: "rgba(82, 117, 107, .16)" },
};
const themeKey = "privatevault.reader.theme";
function storedTheme(): NovelTheme {
  try {
    const value = localStorage.getItem(themeKey);
    return value === "warm" || value === "paper" || value === "night" ? value : "night";
  } catch { return "night"; }
}
const theme = ref<NovelTheme>(storedTheme());
const themeChoices: NovelTheme[] = ["night", "warm", "paper"];
const encodingOptions = [
  { value: "utf-8", label: "UTF-8" },
  { value: "utf-16le", label: "UTF-16 LE" },
  { value: "utf-16be", label: "UTF-16 BE" },
  { value: "gb18030", label: "GB18030" },
];
const widthChoices: TextWidth[] = ["narrow", "standard", "wide"];
const tokens = computed(() => themeTokens[theme.value]);
const themeStyle = computed(() => ({
  "--nv-paper": tokens.value.paper,
  "--nv-surface": tokens.value.surface,
  "--nv-ink": tokens.value.ink,
  "--nv-secondary": tokens.value.secondary,
  "--nv-border": tokens.value.border,
  "--nv-accent": tokens.value.accent,
  "--nv-hit": tokens.value.hit,
}));

const isEpub = computed(() => extensionOf(props.asset.name) === "epub" || props.asset.mime === "application/epub+zip");
const isNovelText = computed(() => extensionOf(props.asset.name) === "txt");

function readProgress(): Partial<NovelProgress> {
  try { return JSON.parse(store.readerProgress) as Partial<NovelProgress>; } catch { return {}; }
}
const savedProgress = readProgress();
const fontSize = ref(Math.min(32, Math.max(14, savedProgress.fontSize ?? 19)));
const lineHeight = ref(Math.min(2.4, Math.max(1.2, savedProgress.lineHeight ?? 1.8)));
const fontFamily = ref<FontFamily>(savedProgress.fontFamily === "serif" || savedProgress.fontFamily === "sans" || savedProgress.fontFamily === "kai"
  ? savedProgress.fontFamily
  : "system");
const fontFamilyCss: Record<FontFamily, string> = {
  system: 'system-ui, -apple-system, "Segoe UI", "Microsoft YaHei", sans-serif',
  serif: '"Source Han Serif SC", "Noto Serif CJK SC", "Songti SC", "SimSun", serif',
  sans: '"Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", "Segoe UI", sans-serif',
  kai: '"KaiTi", "STKaiti", "Kaiti SC", "Microsoft YaHei", serif',
};
const fontFamilyChoices: FontFamily[] = ["system", "serif", "sans", "kai"];
const fontFamilyOptions = computed(() => fontFamilyChoices.map((value) => ({
  value,
  label: t.value(value === "system" ? "fontSystem" : value === "serif" ? "fontSerif" : value === "sans" ? "fontSans" : "fontKai"),
})));
function selectFontFamily(value: string | number | null) {
  changeFontFamily(String(value));
}
function selectEncoding(value: string | number | null) {
  void changeEncoding(String(value) as TextEncoding);
}
const textWidth = ref<TextWidth>(savedProgress.textWidth === "narrow" || savedProgress.textWidth === "wide" ? savedProgress.textWidth : "standard");
const textMode = ref<TextMode>(savedProgress.textMode === "smart" || savedProgress.textMode === "original"
  ? savedProgress.textMode
  // 默认「原始换行」：智能分段会合并硬换行、重排缩进，用户没选过时不该擅自改动原文排版。
  : "original");
const bookmarks = ref<StoredBookmark[]>(Array.isArray(savedProgress.bookmarks)
  ? savedProgress.bookmarks.filter((item) => item && typeof item === "object").slice(0, 100)
  : []);

const modeKey = "privatevault.reader.mode";
const tocPinKey = "privatevault.reader.tocPinned";
const spreadKey = "privatevault.reader.spread";
function storedMode(): ReaderMode {
  try { return localStorage.getItem(modeKey) === "scroll" ? "scroll" : "paged"; } catch { return "paged"; }
}
function storedTocPinned(): boolean {
  try { return localStorage.getItem(tocPinKey) === "1"; } catch { return false; }
}
function storedSpread(): PageSpread {
  try { return localStorage.getItem(spreadKey) === "double" ? "double" : "single"; } catch { return "single"; }
}
const mode = ref<ReaderMode>(storedMode());
const tocPinned = ref(storedTocPinned());
const spread = ref<PageSpread>(storedSpread());
const pageGutter = 32;
let wheelAccum = 0;
let wheelLockUntil = 0;
const tocOpen = ref(false);
const bookTitle = ref(props.asset.name);
const bookAuthor = ref("");
const isFullscreen = ref(false);
const novelRoot = ref<HTMLElement | null>(null);
const topChrome = ref(true);
let chromeHideTimer: number | undefined;
const effectiveMode = computed<ReaderMode>(() => props.preview ? "scroll" : mode.value);

const loading = ref(true);
const error = ref("");
const panel = ref<Panel | null>(null);
const settingsOpen = ref(false);
const notice = ref("");
const searchDraft = ref("");
const searchQuery = ref("");
const searchHits = ref<SearchHit[]>([]);
const searchBusy = ref(false);
const searchTruncated = ref(false);
const searchInput = ref<HTMLInputElement | null>(null);
const SEARCH_RESULT_LIMIT = 200;

const textPreview = ref<TextPreview | null>(null);
const encoding = ref<TextEncoding>(savedProgress.encoding ?? "utf-8");
const chapters = ref<NovelChapter[]>([]);
const chapterIndex = ref(0);
const fullTextLines = ref<string[]>([]);
const textScroll = ref<HTMLElement | null>(null);
const textRatioValue = ref(0);
const stageElement = ref<HTMLElement | null>(null);
const pagedContent = ref<HTMLElement | null>(null);
const pagedWidth = ref(760);
const pagedHeight = ref(600);
const textPageIndex = ref(0);
const textPageCount = ref(1);
const textCharsPerPage = ref(1200);
const scrollStart = ref(0);
const scrollEnd = ref(0);
const sectionElements = new Map<number, HTMLElement>();
let stageResizeObserver: ResizeObserver | null = null;
let scrollRaf = 0;
let suppressScroll = false;
let tocHideTimer: number | undefined;

const epubHost = ref<HTMLElement | null>(null);
const epubBook = shallowRef<Book | null>(null);
const rendition = shallowRef<Rendition | null>(null);
const epubToc = ref<TocRow[]>([]);
const epubChapter = ref("");
const epubChapterPercent = ref(0);
const epubPercent = ref(0);
const currentCfi = ref("");
const currentHref = ref("");
const epubTotalPages = ref(0);
const epubCurrentPage = ref(0);
const epubLocationsReady = ref(false);
let epubSectionCount = 0;
let epubLocationsGeneration = 0;
let resizeObserver: ResizeObserver | null = null;
const epubHighlightNodes: HTMLElement[] = [];
let epubSearchGeneration = 0;

let saveTimer: number | undefined;
let unlistenPreferences: (() => void) | undefined;
let scrollSaveTimer: number | undefined;
let searchTimer: number | undefined;
let noticeTimer: number | undefined;
let stageResizeTimer: number | undefined;

const hasChapters = computed(() => chapters.value.length > 0);
const currentChapter = computed(() => hasChapters.value ? chapters.value[chapterIndex.value] ?? null : null);
const chapterLabel = computed(() => {
  if (isEpub.value) return epubChapter.value || t.value("fullText");
  if (hasChapters.value) return currentChapter.value?.title || t.value("beginning");
  return t.value("fullText");
});
const textWidthPx = computed(() => ({ narrow: 620, standard: 760, wide: 900 }[textWidth.value]));
const textStyle = computed(() => ({
  fontSize: `${fontSize.value}px`,
  lineHeight: lineHeight.value,
  fontFamily: fontFamilyCss[fontFamily.value],
  "--nv-width": `${textWidthPx.value}px`,
}));
function buildTextModel(lines: string[]) {
  const original = lines.join("\n");
  if (textMode.value === "original") return { original, paragraphs: [] as TextSegment[][], tooLarge: false };
  const paragraphs = reflowParagraphs(lines);
  const tooLarge = paragraphs.length > MAX_SMART_PARAGRAPHS;
  if (tooLarge) return { original, paragraphs: [] as TextSegment[][], tooLarge };
  const query = searchQuery.value.trim().toLocaleLowerCase();
  if (!query) return { original, paragraphs: paragraphs.map((text): TextSegment[] => [{ text }]), tooLarge };
  let hit = 0;
  const rendered = paragraphs.map((paragraph) => {
    const segments: TextSegment[] = [];
    const lower = paragraph.toLocaleLowerCase();
    let start = 0;
    let index = lower.indexOf(query);
    while (index !== -1) {
      if (index > start) segments.push({ text: paragraph.slice(start, index) });
      segments.push({ text: paragraph.slice(index, index + query.length), hit: hit++ });
      start = index + query.length;
      index = lower.indexOf(query, start);
    }
    if (start < paragraph.length) segments.push({ text: paragraph.slice(start) });
    return segments;
  });
  return { original, paragraphs: rendered, tooLarge };
}
function sourceLines(index: number): string[] {
  if (hasChapters.value) return index >= 0 ? chapters.value[index]?.lines ?? [] : [];
  return fullTextLines.value;
}
function modelFor(index: number) {
  return buildTextModel(sourceLines(index));
}
const pagedModel = computed(() => modelFor(chapterIndex.value));
const scrollIndices = computed<number[]>(() => {
  if (!hasChapters.value) return [-1];
  const result: number[] = [];
  for (let index = scrollStart.value; index <= scrollEnd.value; index += 1) result.push(index);
  return result;
});
const scrollSections = computed(() => scrollIndices.value.map((index) => ({
  index,
  title: index >= 0 ? chapters.value[index]?.title || t.value("beginning") : t.value("fullText"),
  model: modelFor(index),
})));
const textCharCounts = computed(() => hasChapters.value
  ? chapters.value.map((chapter) => chapter.lines.reduce((sum, line) => sum + line.length, 0))
  : [fullTextLines.value.reduce((sum, line) => sum + line.length, 0)]);
const totalTextChars = computed(() => textCharCounts.value.reduce((sum, value) => sum + value, 0));
const textTotalPages = computed(() => estimatedTotalPages(totalTextChars.value, textCharsPerPage.value));
const chapterStartPages = computed(() => estimatedPageStarts(textCharCounts.value, textCharsPerPage.value));
const textBookPage = computed<number | null>(() => {
  if (isEpub.value) return epubLocationsReady.value ? epubCurrentPage.value : null;
  const start = chapterStartPages.value[chapterIndex.value] ?? 1;
  if (effectiveMode.value === "paged") return Math.min(textTotalPages.value, start + textPageIndex.value);
  const chapterPages = Math.max(1, Math.ceil((textCharCounts.value[chapterIndex.value] ?? 0) / textCharsPerPage.value));
  return Math.min(textTotalPages.value, start + Math.round(textRatioValue.value * chapterPages));
});
const textChapterPercent = computed(() => effectiveMode.value === "paged"
  ? Math.round((textPageIndex.value / Math.max(1, textPageCount.value)) * 100)
  : Math.round(textRatioValue.value * 100));
const textBookPercent = computed(() => {
  if (textBookPage.value !== null) return Math.round((textBookPage.value / Math.max(1, textTotalPages.value)) * 100);
  return hasChapters.value
    ? Math.round(((chapterIndex.value + textRatioValue.value) / chapters.value.length) * 100)
    : Math.round(textRatioValue.value * 100);
});
const chapterPercent = computed(() => isEpub.value ? Math.round(epubChapterPercent.value * 100) : textChapterPercent.value);
const bookPercent = computed(() => {
  if (!isEpub.value) return textBookPercent.value;
  return epubLocationsReady.value && epubTotalPages.value > 0
    ? Math.min(100, Math.round((epubCurrentPage.value / epubTotalPages.value) * 100))
    : Math.round(epubPercent.value * 100);
});
const progressLabel = computed(() => t.value("chapterProgress", { chapter: chapterPercent.value, book: bookPercent.value }));
const pageLabel = computed(() => textBookPage.value === null
  ? progressLabel.value
  : t.value("pageOf", { page: textBookPage.value, pages: isEpub.value ? epubTotalPages.value : textTotalPages.value }));
const tocVisible = computed(() => !props.preview && (tocPinned.value || tocOpen.value));
const pagedSpreadWidth = computed(() => spread.value === "double" ? pagedWidth.value * 2 + pageGutter : pagedWidth.value);
const spreadStep = computed(() => spread.value === "double" ? 2 : 1);
const pagedWindowStyle = computed(() => ({ width: `${pagedSpreadWidth.value}px`, height: `${pagedHeight.value}px` }));
const pagedContentStyle = computed(() => ({
  ...textStyle.value,
  "--nv-page-width": `${pagedWidth.value}px`,
  "--nv-page-gutter": `${pageGutter}px`,
  "--nv-spread-width": `${pagedSpreadWidth.value}px`,
  "--nv-page-height": `${pagedHeight.value}px`,
  transform: `translateX(${-textPageIndex.value * (pagedWidth.value + pageGutter)}px)`,
}));
const footerPrevLabel = computed(() => effectiveMode.value === "paged" ? t.value("previousPage") : t.value("previousChapter"));
const footerNextLabel = computed(() => effectiveMode.value === "paged" ? t.value("nextPage") : t.value("nextChapter"));
const footerAtStart = computed(() => {
  if (isEpub.value) return false;
  if (!hasChapters.value) return effectiveMode.value === "paged" ? textPageIndex.value === 0 : textRatioValue.value <= 0.001;
  return chapterIndex.value === 0 && (effectiveMode.value === "paged" ? textPageIndex.value === 0 : textRatioValue.value <= 0.001);
});
const footerAtEnd = computed(() => {
  if (isEpub.value) return false;
  if (!hasChapters.value) return effectiveMode.value === "paged" ? textPageIndex.value >= textPageCount.value - 1 : textRatioValue.value >= 0.999;
  return chapterIndex.value === chapters.value.length - 1
    && (effectiveMode.value === "paged" ? textPageIndex.value >= textPageCount.value - 1 : textRatioValue.value >= 0.999);
});
function footerPrev() {
  if (isEpub.value) {
    if (effectiveMode.value === "paged") void epubNextPage(-1);
    else void epubChapterStep(-1);
    return;
  }
  if (effectiveMode.value === "paged") void prevTextPage();
  else void goChapter(chapterIndex.value - 1);
}
function footerNext() {
  if (isEpub.value) {
    if (effectiveMode.value === "paged") void epubNextPage(1);
    else void epubChapterStep(1);
    return;
  }
  if (effectiveMode.value === "paged") void nextTextPage();
  else void goChapter(chapterIndex.value + 1);
}
const searchStatus = computed(() => {
  if (searchBusy.value) return t.value("searching");
  if (!searchQuery.value) return "";
  if (!searchHits.value.length) return t.value("searchEmpty");
  return t.value("searchResults", { count: searchHits.value.length });
});
const contentRows = computed<Array<{ label: string; href?: string; index?: number; level: number }>>(() => isEpub.value
  ? epubToc.value.map((row) => ({ label: row.label, href: row.href, level: row.level }))
  : chapters.value.map((chapter, index) => ({ label: chapter.title || t.value("beginning"), index, level: 0 })));
const bookmarkRows = computed(() => bookmarks.value.map((bookmark, index) => ({
  index,
  label: bookmark.l || (typeof bookmark.c === "number" ? chapters.value[bookmark.c]?.title || t.value("beginning") : t.value("fullText")),
  percent: Math.round((bookmark.p ?? bookmark.r ?? 0) * 100),
})));

function persistMode(value: ReaderMode) {
  writeStored(modeKey, value);
  broadcastPreference(modeKey, value);
}
function persistTocPinned(value: boolean) {
  writeStored(tocPinKey, value ? "1" : "0");
  broadcastPreference(tocPinKey, value ? "1" : "0");
}
function showToc() {
  if (props.preview) return;
  window.clearTimeout(tocHideTimer);
  tocOpen.value = true;
}
function scheduleHideToc() {
  if (props.preview || tocPinned.value) return;
  window.clearTimeout(tocHideTimer);
  tocHideTimer = window.setTimeout(() => { tocOpen.value = false; }, 350);
}
function toggleToc() {
  if (props.preview) return;
  if (tocPinned.value) {
    tocPinned.value = false;
    persistTocPinned(false);
    tocOpen.value = false;
    return;
  }
  tocOpen.value = !tocOpen.value;
}
function toggleTocPin() {
  tocPinned.value = !tocPinned.value;
  persistTocPinned(tocPinned.value);
  if (tocPinned.value) tocOpen.value = false;
  else tocOpen.value = true;
}
function tocPageLabel(row: { href?: string; index?: number }): string {
  if (isEpub.value) {
    if (!epubLocationsReady.value) {
      const section = row.href ? epubBook.value?.spine.get(normalizeHref(row.href)) : null;
      return `${Math.round(((section?.index ?? 0) / Math.max(1, epubSectionCount)) * 100)}%`;
    }
    const section = row.href ? epubBook.value?.spine.get(normalizeHref(row.href)) : null;
    try {
      const location = section?.cfiBase ? epubBook.value?.locations.locationFromCfi(section.cfiBase) : -1;
      return typeof location === "number" && location >= 0 ? String(location + 1) : "—";
    } catch {
      return "—";
    }
  }
  return String(chapterStartPages.value[row.index ?? 0] ?? 1);
}
function scheduleChromeHide() {
  if (!isFullscreen.value || props.preview || settingsOpen.value || panel.value) return;
  window.clearTimeout(chromeHideTimer);
  chromeHideTimer = window.setTimeout(() => {
    topChrome.value = false;
  }, 700);
}
function onReaderPointerMove(event: PointerEvent) {
  if (!isFullscreen.value || props.preview) return;
  if (settingsOpen.value || panel.value) {
    window.clearTimeout(chromeHideTimer);
    topChrome.value = true;
    return;
  }
  const root = novelRoot.value;
  if (!root) return;
  const rect = root.getBoundingClientRect();
  const y = event.clientY - rect.top;
  window.clearTimeout(chromeHideTimer);
  if (y <= 64) {
    topChrome.value = true;
  } else {
    scheduleChromeHide();
  }
}
async function toggleFullscreen() {
  if (props.preview) return;
  const next = !isFullscreen.value;
  try {
    if (isTauriAvailable()) await getCurrentWindow().setFullscreen(next);
    else if (next) await document.documentElement.requestFullscreen();
    else if (document.fullscreenElement) await document.exitFullscreen();
  } catch { return; }
  isFullscreen.value = next;
  store.setReaderFullscreen(next);
  topChrome.value = !next;
}
async function exitFullscreen() {
  if (!isFullscreen.value && !store.readerFullscreen) return;
  try {
    if (isTauriAvailable()) await getCurrentWindow().setFullscreen(false);
    else if (document.fullscreenElement) await document.exitFullscreen();
  } catch { /* Window state is restored on unmount. */ }
  isFullscreen.value = false;
  store.setReaderFullscreen(false);
  topChrome.value = true;
}

function flashNotice(message: string) {
  notice.value = message;
  window.clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => { notice.value = ""; }, 2400);
}
function progressJson(value: Record<string, unknown>) {
  store.updateReaderProgress(JSON.stringify({ v: 1, ...value }));
}
function compactBookmarks(items = bookmarks.value) {
  return items.map((bookmark) => bookmark.f
    ? { f: bookmark.f, p: bookmark.p ?? 0, l: (bookmark.l ?? "").slice(0, 60) }
    : { c: bookmark.c, r: bookmark.r ?? 0 });
}
function textProgressValue(items = bookmarks.value): Record<string, unknown> {
  return {
    type: "text", encoding: encoding.value, fontSize: fontSize.value, lineHeight: lineHeight.value,
    fontFamily: fontFamily.value, textMode: textMode.value, textWidth: textWidth.value, ratio: textRatio(),
    ...(hasChapters.value ? { chapter: chapterIndex.value } : {}),
    bookmarks: compactBookmarks(items),
  };
}
function epubProgressValue(items = bookmarks.value): Record<string, unknown> {
  return {
    type: "epub", cfi: currentCfi.value, percentage: epubPercent.value,
    fontSize: fontSize.value, lineHeight: lineHeight.value, fontFamily: fontFamily.value, bookmarks: compactBookmarks(items),
  };
}
function progressString(items = bookmarks.value): string {
  return JSON.stringify({ v: 1, ...(isEpub.value ? epubProgressValue(items) : textProgressValue(items)) });
}
function clampRatio(value: number): number {
  return Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0));
}
function sectionTop(section: HTMLElement, container: HTMLElement): number {
  return section.getBoundingClientRect().top - container.getBoundingClientRect().top + container.scrollTop;
}
function textRatio(): number {
  if (effectiveMode.value === "paged") {
    return textPageIndex.value / Math.max(1, textPageCount.value - 1);
  }
  const element = textScroll.value;
  if (!element) return 0;
  if (hasChapters.value) {
    const section = sectionElements.get(chapterIndex.value);
    if (section && section.offsetHeight > 0) {
      return clampRatio((element.scrollTop - sectionTop(section, element)) / section.offsetHeight);
    }
  }
  const maximum = element.scrollHeight - element.clientHeight;
  return maximum > 0 ? clampRatio(element.scrollTop / maximum) : 0;
}
function updateTextRatio() {
  if (effectiveMode.value === "scroll" && hasChapters.value) {
    const element = textScroll.value;
    if (element) {
      let active = chapterIndex.value;
      for (let index = scrollStart.value; index <= scrollEnd.value; index += 1) {
        const section = sectionElements.get(index);
        if (section && element.scrollTop >= sectionTop(section, element) - 8) active = index;
      }
      if (active !== chapterIndex.value) chapterIndex.value = active;
    }
  }
  textRatioValue.value = textRatio();
}
function updatePageMetrics() {
  const stage = stageElement.value;
  if (!stage) return;
  const available = Math.max(240, stage.clientWidth - 48);
  const maxPage = spread.value === "double" ? (available - pageGutter) / 2 : available;
  pagedWidth.value = Math.max(220, Math.round(Math.min(textWidthPx.value, maxPage)));
  pagedHeight.value = Math.max(220, Math.round(stage.clientHeight - 56));
  textCharsPerPage.value = estimateCharsPerPage({
    width: pagedWidth.value,
    height: pagedHeight.value,
    fontSize: fontSize.value,
    lineHeight: lineHeight.value,
  });
}
function measureTextPageCount(content: HTMLElement): number {
  const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
  let last: Text | null = null;
  let node = walker.nextNode();
  while (node) {
    if ((node.textContent?.length ?? 0) > 0) last = node as Text;
    node = walker.nextNode();
  }
  if (!last) return 1;
  const length = last.textContent?.length ?? 0;
  const range = document.createRange();
  range.setStart(last, Math.max(0, length - 1));
  range.setEnd(last, length);
  const left = range.getBoundingClientRect().left - content.getBoundingClientRect().left;
  return Math.max(1, Math.floor(left / Math.max(1, pagedWidth.value + pageGutter) + 1.0001));
}
function updateTextPages() {
  const content = pagedContent.value;
  if (!content) return;
  const measured = measureTextPageCount(content);
  const scrollMeasured = Math.max(1, Math.round(content.scrollWidth / Math.max(1, pagedWidth.value + pageGutter)));
  textPageCount.value = Math.max(measured, scrollMeasured);
  textPageIndex.value = snapPage(textPageIndex.value);
  textRatioValue.value = textRatio();
}
function snapPage(index: number): number {
  const step = spreadStep.value;
  return Math.max(0, Math.min(textPageCount.value - 1, Math.floor(index / step) * step));
}
function textOffsetAtPoint(x: number, y: number, root: HTMLElement): number | null {
  const range = document.caretRangeFromPoint(x, y);
  if (!range || !root.contains(range.startContainer)) return null;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let total = 0;
  let node = walker.nextNode();
  while (node) {
    if (node === range.startContainer) return total + range.startOffset;
    total += node.textContent?.length ?? 0;
    node = walker.nextNode();
  }
  return null;
}
function rangeAtOffset(offset: number, root: HTMLElement): Range | null {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let remaining = Math.max(0, offset);
  let node = walker.nextNode();
  while (node) {
    const length = node.textContent?.length ?? 0;
    if (remaining <= length) {
      const range = document.createRange();
      range.setStart(node, remaining);
      range.collapse(true);
      return range;
    }
    remaining -= length;
    node = walker.nextNode();
  }
  return null;
}
function capturePageOffset(): number {
  const content = pagedContent.value;
  if (!content) return 0;
  const rect = content.getBoundingClientRect();
  const x = rect.left + textPageIndex.value * (pagedWidth.value + pageGutter) + 4;
  const y = rect.top + Math.max(8, fontSize.value * 0.6);
  return textOffsetAtPoint(x, y, content) ?? 0;
}
function restorePageOffset(offset: number) {
  const content = pagedContent.value;
  if (!content) return;
  const range = rangeAtOffset(offset, content);
  if (!range) { textPageIndex.value = 0; return; }
  const page = Math.round((range.getBoundingClientRect().left - content.getBoundingClientRect().left) / Math.max(1, pagedWidth.value + pageGutter));
  textPageIndex.value = snapPage(page);
  textRatioValue.value = textRatio();
}
function setTextPage(index: number) {
  textPageIndex.value = snapPage(index);
  textRatioValue.value = textRatio();
  saveTextProgress();
}
function setupScrollWindow(index: number) {
  if (!hasChapters.value) { scrollStart.value = -1; scrollEnd.value = -1; return; }
  const [start, end] = scrollWindowAround(index, chapters.value.length, 1);
  scrollStart.value = start;
  scrollEnd.value = end;
}
function setSectionRef(index: number, element: unknown) {
  if (element instanceof HTMLElement) sectionElements.set(index, element);
  else sectionElements.delete(index);
}
async function scrollToChapter(index: number, ratio = 0) {
  if (!hasChapters.value) return;
  setupScrollWindow(index);
  await nextTick();
  const element = textScroll.value;
  const section = sectionElements.get(index);
  if (!element || !section) return;
  suppressScroll = true;
  element.scrollTop = sectionTop(section, element) + clampRatio(ratio) * section.offsetHeight;
  updateTextRatio();
  suppressScroll = false;
}
async function appendScrollChapter() {
  const element = textScroll.value;
  if (!element || !hasChapters.value || scrollEnd.value >= chapters.value.length - 1) return;
  suppressScroll = true;
  const removedIndex = scrollStart.value;
  const removed = sectionElements.get(removedIndex);
  const removedHeight = removed?.offsetHeight ?? 0;
  scrollEnd.value += 1;
  const trimmed = scrollEnd.value - scrollStart.value + 1 > 3;
  if (trimmed) scrollStart.value += 1;
  await nextTick();
  if (trimmed) element.scrollTop = Math.max(0, element.scrollTop - removedHeight);
  updateTextRatio();
  suppressScroll = false;
}
async function prependScrollChapter() {
  const element = textScroll.value;
  if (!element || !hasChapters.value || scrollStart.value <= 0) return;
  suppressScroll = true;
  const oldHeight = element.scrollHeight;
  scrollStart.value -= 1;
  const trimmed = scrollEnd.value - scrollStart.value + 1 > 3;
  if (trimmed) scrollEnd.value -= 1;
  await nextTick();
  element.scrollTop += element.scrollHeight - oldHeight;
  updateTextRatio();
  suppressScroll = false;
}
function scheduleScrollWindow() {
  if (scrollRaf) return;
  scrollRaf = window.requestAnimationFrame(() => {
    scrollRaf = 0;
    if (suppressScroll || effectiveMode.value !== "scroll" || !hasChapters.value) return;
    const element = textScroll.value;
    if (!element) return;
    if (element.scrollTop + element.clientHeight >= element.scrollHeight - 480 && scrollEnd.value < chapters.value.length - 1) {
      void appendScrollChapter();
    } else if (element.scrollTop < 320 && scrollStart.value > 0) {
      void prependScrollChapter();
    }
  });
}
async function restoreTextPosition(saved: Partial<NovelProgress>) {
  if (effectiveMode.value === "paged") {
    await nextTick();
    updatePageMetrics();
    updateTextPages();
    textPageIndex.value = snapPage(Math.round(clampRatio(saved.ratio ?? 0) * (textPageCount.value - 1)));
    textRatioValue.value = textRatio();
    return;
  }
  await scrollToChapter(chapterIndex.value, typeof saved.ratio === "number" ? saved.ratio : 0);
}
function saveTextProgress() {
  if (!isCurrentSession()) return;
  progressJson(textProgressValue());
}
function saveEpubProgress() {
  if (!isCurrentSession() || !currentCfi.value) return;
  progressJson(epubProgressValue());
}
function saveProgress() { if (isEpub.value) saveEpubProgress(); else saveTextProgress(); }
async function persist() { if (isCurrentSession()) await store.persistReaderProgress(); }
function onVisibilityChange() { if (document.visibilityState === "hidden") void persist(); }
// ADR-0028 第 12 条：Windows 下窗口仅失焦仍可见时 visibilityState 不变，补原生 blur 保存。
function onWindowBlur() { void persist(); }

async function loadText() {
  loading.value = true; error.value = "";
  try {
    const preview = await managerApi.readTextPreview(props.ticket.token, savedProgress.encoding);
    textPreview.value = preview;
    encoding.value = preview.encoding;
    chapters.value = isNovelText.value ? parseNovel(preview.text) : [];
    fullTextLines.value = hasChapters.value ? [] : splitLines(preview.text);
    const requested = typeof savedProgress.chapter === "number" ? savedProgress.chapter : 0;
    chapterIndex.value = hasChapters.value ? Math.max(0, Math.min(chapters.value.length - 1, requested)) : 0;
    if (effectiveMode.value === "scroll") setupScrollWindow(chapterIndex.value);
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    loading.value = false;
  }
  await nextTick();
  setActiveChapter(savedProgress);
  updatePageMetrics();
  await restoreTextPosition(savedProgress);
}
async function changeEncoding(value: TextEncoding) {
  const previous = encoding.value;
  const saved: Partial<NovelProgress> = { chapter: hasChapters.value ? chapterIndex.value : undefined, ratio: textRatio() };
  encoding.value = value;
  try {
    const preview = await managerApi.readTextPreview(props.ticket.token, value);
    textPreview.value = preview;
    encoding.value = preview.encoding;
    chapters.value = isNovelText.value ? parseNovel(preview.text) : [];
    fullTextLines.value = hasChapters.value ? [] : splitLines(preview.text);
    chapterIndex.value = hasChapters.value ? Math.max(0, Math.min(chapters.value.length - 1, saved.chapter ?? 0)) : 0;
    if (effectiveMode.value === "scroll") setupScrollWindow(chapterIndex.value);
    await nextTick();
    setActiveChapter(saved);
    updatePageMetrics();
    await restoreTextPosition(saved);
    saveTextProgress();
  } catch (cause) {
    encoding.value = previous;
    error.value = errorMessage(cause);
  }
}
function setActiveChapter(saved: Partial<NovelProgress>) {
  if (!hasChapters.value) return;
  chapterIndex.value = Math.max(0, Math.min(chapters.value.length - 1, typeof saved.chapter === "number" ? saved.chapter : 0));
}
function onTextScroll() {
  if (effectiveMode.value !== "scroll") return;
  if (!suppressScroll) {
    updateTextRatio();
    scheduleScrollWindow();
  }
  window.clearTimeout(scrollSaveTimer);
  scrollSaveTimer = window.setTimeout(saveTextProgress, 200);
}
async function goChapter(index: number, page: number | "last" = 0) {
  if (!hasChapters.value) return;
  const next = Math.max(0, Math.min(chapters.value.length - 1, index));
  chapterIndex.value = next;
  window.clearTimeout(scrollSaveTimer);
  if (effectiveMode.value === "paged") {
    textPageIndex.value = page === "last" ? 0 : page;
    await nextTick();
    updatePageMetrics();
    updateTextPages();
    textPageIndex.value = page === "last" ? snapPage(textPageCount.value - 1) : snapPage(page);
    textRatioValue.value = textRatio();
    saveTextProgress();
    return;
  }
  await scrollToChapter(next, 0);
  saveTextProgress();
}
async function nextTextPage() {
  if (effectiveMode.value !== "paged") return;
  const step = spreadStep.value;
  if (textPageIndex.value + step < textPageCount.value) { setTextPage(textPageIndex.value + step); return; }
  if (hasChapters.value && chapterIndex.value < chapters.value.length - 1) await goChapter(chapterIndex.value + 1, 0);
}
async function prevTextPage() {
  if (effectiveMode.value !== "paged") return;
  const step = spreadStep.value;
  if (textPageIndex.value > 0) { setTextPage(textPageIndex.value - step); return; }
  if (hasChapters.value && chapterIndex.value > 0) await goChapter(chapterIndex.value - 1, "last");
}
function scrollText(fraction: number) {
  const element = textScroll.value;
  if (element) element.scrollBy({ top: fraction * element.clientHeight, behavior: "smooth" });
}
function persistSpread(value: PageSpread) {
  writeStored(spreadKey, value);
  broadcastPreference(spreadKey, value);
}
function setSpread(next: PageSpread) {
  if (props.preview || spread.value === next) return;
  const offset = effectiveMode.value === "paged" && !isEpub.value ? capturePageOffset() : 0;
  spread.value = next;
  persistSpread(next);
  if (isEpub.value) {
    if (effectiveMode.value === "paged") void applyEpubFlow();
    return;
  }
  if (effectiveMode.value !== "paged") return;
  void nextTick(() => {
    updatePageMetrics();
    updateTextPages();
    restorePageOffset(offset);
    saveTextProgress();
  });
}
function normalizedWheel(event: WheelEvent): number {
  return event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY;
}
let fontWheelLockUntil = 0;
function adjustFont(delta: number) {
  const now = Date.now();
  if (now < fontWheelLockUntil) return;
  fontWheelLockUntil = now + 80;
  fontSize.value = Math.max(14, Math.min(32, fontSize.value + delta));
}
function onRootWheel(event: WheelEvent) {
  if (!event.ctrlKey) return;
  event.preventDefault();
  event.stopPropagation();
  adjustFont(event.deltaY < 0 ? 1 : -1);
}
function onScrollWheel(event: WheelEvent) {
  if (effectiveMode.value !== "scroll" || event.ctrlKey) return;
  event.preventDefault();
  wheelTurn(normalizedWheel(event), () => scrollText(0.85), () => scrollText(-0.85));
}
function changeFontFamily(value: string) {
  if (value === "system" || value === "serif" || value === "sans" || value === "kai") {
    fontFamily.value = value;
  }
}
function wheelTurn(deltaY: number, forward: () => void, backward: () => void) {
  const now = Date.now();
  if (now < wheelLockUntil) return;
  wheelAccum += deltaY;
  if (Math.abs(wheelAccum) < 40) return;
  const down = wheelAccum > 0;
  wheelAccum = 0;
  wheelLockUntil = now + 260;
  if (down) forward(); else backward();
}
function onPagedWheel(event: WheelEvent) {
  if (effectiveMode.value !== "paged") return;
  event.preventDefault();
  wheelTurn(normalizedWheel(event), () => void nextTextPage(), () => void prevTextPage());
}
function onEpubWheel(event: WheelEvent) {
  if (event.ctrlKey) {
    event.preventDefault();
    adjustFont(event.deltaY < 0 ? 1 : -1);
    return;
  }
  event.preventDefault();
  if (effectiveMode.value === "paged") {
    wheelTurn(normalizedWheel(event), () => void epubNextPage(1), () => void epubNextPage(-1));
    return;
  }
  wheelTurn(normalizedWheel(event), () => epubScrollBy(0.85), () => epubScrollBy(-0.85));
}
function setMode(next: ReaderMode) {
  if (props.preview || mode.value === next) return;
  const saved = { chapter: chapterIndex.value, ratio: textRatio() };
  mode.value = next;
  persistMode(next);
  if (isEpub.value) { void applyEpubFlow(); return; }
  void (async () => {
    textPageIndex.value = 0;
    if (effectiveMode.value === "scroll") setupScrollWindow(chapterIndex.value);
    await nextTick();
    updatePageMetrics();
    if (effectiveMode.value === "paged") {
      updateTextPages();
      textPageIndex.value = Math.max(0, Math.min(textPageCount.value - 1, Math.round(saved.ratio * (textPageCount.value - 1))));
      textRatioValue.value = textRatio();
    } else {
      await scrollToChapter(chapterIndex.value, saved.ratio);
    }
    saveTextProgress();
  })();
}

function normalizeHref(href: string) { return href.split("#")[0] ?? href; }
function tocLabelForHref(href: string): string {
  const base = normalizeHref(href);
  const row = epubToc.value.find((item) => normalizeHref(item.href) === base);
  if (row) return row.label;
  const index = Math.max(0, epubBook.value?.spine.get(href)?.index ?? 0);
  return t.value("section", { n: index + 1 });
}
function flattenNav(items: any[], level = 0): TocRow[] {
  const rows: TocRow[] = [];
  for (const item of items) {
    if (item?.href && item?.label) rows.push({ label: String(item.label), href: String(item.href), level });
    if (Array.isArray(item?.subitems)) rows.push(...flattenNav(item.subitems, level + 1));
  }
  return rows;
}
function sanitizeEpubContents(contents: any) {
  const doc = contents?.document as Document | undefined;
  if (!doc) return;
  const meta = doc.createElement("meta");
  meta.setAttribute("http-equiv", "Content-Security-Policy");
  meta.setAttribute("content", "default-src 'none'; img-src data: blob:; style-src 'unsafe-inline' data: blob:; font-src data: blob:;");
  doc.head?.prepend(meta);
  // Keep <base>: EPUB.js needs it to resolve archive resources. Remote CSS URLs are blocked by the CSP above.
  doc.querySelectorAll("script,iframe,object,embed,form,input,button,textarea,select,video,audio,source").forEach((node) => node.remove());
  const external = (value: string) => /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(value) && !/^(?:blob:|data:)/i.test(value);
  doc.querySelectorAll("meta").forEach((meta) => {
    if ((meta.getAttribute("http-equiv") ?? "").toLowerCase() === "refresh") meta.remove();
  });
  doc.querySelectorAll("link[rel]").forEach((link) => {
    const rel = (link.getAttribute("rel") ?? "").toLowerCase();
    if (!rel.split(/\s+/).includes("stylesheet") || external((link.getAttribute("href") ?? "").trim())) link.remove();
  });
  doc.querySelectorAll("*").forEach((element) => {
    for (const attribute of [...element.attributes]) {
      const name = attribute.name.toLowerCase();
      const value = attribute.value.trim();
      if (name.startsWith("on") || name === "srcdoc" || name === "formaction" || name === "srcset" || name === "ping") element.removeAttribute(attribute.name);
      else if (name === "href" && external(value)) element.removeAttribute(attribute.name);
      else if ((name === "src" || name === "poster" || name === "xlink:href") && external(value)) element.removeAttribute(attribute.name);
    }
  });
  doc.addEventListener("keydown", (event) => keydown(event));
  doc.addEventListener("wheel", (event) => onEpubWheel(event), { passive: false });
}
function epubThemeRules() {
  const value = tokens.value;
  return {
    "html": { "background": `${value.paper} !important` },
    "body": { "background": `${value.paper} !important`, "color": `${value.ink} !important`, "line-height": `${lineHeight.value} !important` },
    "p": { "color": `${value.ink} !important` },
    "a": { "color": `${value.accent} !important` },
    "img": { "max-width": "100% !important", "height": "auto !important" },
    "::selection": { "background": `${value.hit} !important` },
  };
}
function applyEpubTheme() {
  const view = rendition.value;
  if (!view) return;
  view.themes.register("pv-reader", epubThemeRules());
  view.themes.select("pv-reader");
  view.themes.override("font-size", `${fontSize.value}px`, true);
  view.themes.override("font-family", fontFamilyCss[fontFamily.value], true);
  for (const node of epubHighlightNodes) node.style.setProperty("background", tokens.value.hit, "important");
}
async function generateEpubLocations(book: Book) {
  const generation = ++epubLocationsGeneration;
  try {
    await book.locations.generate(1200);
    if (generation !== epubLocationsGeneration) return;
    epubTotalPages.value = Math.max(1, book.locations.length());
    const location = book.locations.locationFromCfi(currentCfi.value);
    if (typeof location === "number" && location >= 0) {
      epubCurrentPage.value = Math.min(epubTotalPages.value, location + 1);
    }
    epubLocationsReady.value = true;
  } catch { /* Percent progress remains available. */ }
}
async function applyEpubFlow() {
  const view = rendition.value;
  const book = epubBook.value;
  if (!view || !book) return;
  try {
    view.flow(mode.value === "paged" ? "paginated" : "scrolled");
    view.spread(spread.value === "double" ? "always" : "none");
    await nextTick();
    const href = currentHref.value || book.spine.get(0)?.href;
    if (href) await view.display(currentCfi.value || href);
    applyEpubTheme();
  } catch { /* Keep the current flow; relocation still updates progress. */ }
}
async function epubChapterStep(delta: number) {
  const book = epubBook.value;
  const view = rendition.value;
  if (!book || !view) return;
  const currentIndex = book.spine.get(currentHref.value)?.index ?? 0;
  const section = book.spine.get(Math.max(0, Math.min(epubSectionCount - 1, currentIndex + delta)));
  if (!section?.href) return;
  try { await view.display(section.href); } catch { /* Boundary. */ }
}
let epubScrollLockUntil = 0;
function epubScrollBy(fraction: number) {
  const view: any = rendition.value;
  const manager = view?.manager;
  const container: HTMLElement | undefined = manager?.container;
  if (!manager || !container) return;
  const down = fraction > 0;
  const maximum = Math.max(0, container.scrollHeight - container.clientHeight);
  const delta = Math.abs(fraction) * Math.max(1, container.clientHeight);
  if (down && container.scrollTop >= maximum - 4) {
    if (Date.now() < epubScrollLockUntil) return;
    epubScrollLockUntil = Date.now() + 500;
    const before = currentHref.value;
    void Promise.resolve(view.next()).then(() => {
      window.setTimeout(() => {
        if (currentHref.value === before) return;
        try { manager.container.scrollTop = 0; } catch { /* Section changed. */ }
      }, 40);
    }).catch(() => undefined);
    return;
  }
  if (!down && container.scrollTop <= 4) {
    if (Date.now() < epubScrollLockUntil) return;
    epubScrollLockUntil = Date.now() + 500;
    const before = currentHref.value;
    void Promise.resolve(view.prev()).then(() => {
      window.setTimeout(() => {
        if (currentHref.value === before) return;
        try {
          const next = manager.container as HTMLElement;
          next.scrollTop = next.scrollHeight;
        } catch { /* Section changed. */ }
      }, 40);
    }).catch(() => undefined);
    return;
  }
  manager.scrollBy(0, down ? delta : -delta, true);
}
async function loadEpub() {
  loading.value = true; error.value = "";
  try {
    const response = await fetch(props.ticket.streamUrl, { credentials: "omit", cache: "no-store" });
    if (!response.ok) throw new Error(t.value("epubLoadFailed", { status: response.status }));
    const buffer = await response.arrayBuffer();
    if (buffer.byteLength > 64 * 1024 * 1024) throw new Error(t.value("epubTooLarge"));
    // EPUB.js uses JSZip without entry/expansion caps; validate the central directory first.
    try {
      new ZipArchive(new Uint8Array(buffer));
    } catch {
      throw new Error(t.value("epubInvalidArchive"));
    }
    const { default: ePub } = await import("epubjs");
    const book = ePub(buffer);
    epubBook.value = book;
    await book.ready;
    try {
      const metadata = await book.loaded.metadata;
      bookTitle.value = String(metadata?.title || props.asset.name);
      bookAuthor.value = String(metadata?.creator || "");
    } catch {
      bookTitle.value = props.asset.name;
      bookAuthor.value = "";
    }
    const navigation = await book.loaded.navigation;
    epubToc.value = flattenNav(navigation.toc ?? []);
    epubSectionCount = 0;
    book.spine.each(() => { epubSectionCount += 1; });
    if (!epubToc.value.length) {
      let index = 0;
      book.spine.each((section: any) => {
        epubToc.value.push({ label: t.value("section", { n: index + 1 }), href: section.href, level: 0 });
        index += 1;
      });
    }
    if (!epubHost.value) throw new Error(t.value("epubOpenFailed"));
    const view = book.renderTo(epubHost.value, {
      width: "100%", height: "100%",
      flow: effectiveMode.value === "paged" ? "paginated" : "scrolled",
      spread: spread.value === "double" ? "always" : "none", minSpreadWidth: 800,
    });
    rendition.value = view;
    view.hooks.content.register(sanitizeEpubContents);
    view.on("relocated", (location: any) => {
      const start = location?.start;
      if (!start) return;
      currentCfi.value = String(start.cfi ?? "");
      currentHref.value = normalizeHref(String(start.href ?? ""));
      epubChapter.value = tocLabelForHref(String(start.href ?? ""));
      const displayed = start.displayed;
      epubChapterPercent.value = displayed?.total ? displayed.page / displayed.total : 0;
      const sectionIndex = Math.max(0, book.spine.get(start.href)?.index ?? 0);
      epubPercent.value = Math.min(1, (sectionIndex + epubChapterPercent.value) / Math.max(1, epubSectionCount));
      if (epubLocationsReady.value) {
        const location = book.locations.locationFromCfi(currentCfi.value);
        if (typeof location === "number" && location >= 0) {
          epubCurrentPage.value = Math.min(epubTotalPages.value, location + 1);
        }
      }
      saveEpubProgress();
    });
    applyEpubTheme();
    const target = savedProgress.cfi || (typeof savedProgress.chapter === "number" ? book.spine.get(savedProgress.chapter)?.href : undefined);
    const firstHref = book.spine.get(0)?.href;
    try {
      await view.display(target || firstHref);
    } catch {
      await view.display(firstHref);
    }
    void generateEpubLocations(book);
    loading.value = false;
    await nextTick();
    let lastWidth = epubHost.value?.clientWidth ?? 0;
    let lastHeight = epubHost.value?.clientHeight ?? 0;
    resizeObserver = new ResizeObserver(() => {
      const host = epubHost.value;
      const active = rendition.value;
      if (!host || !active) return;
      const width = host.clientWidth;
      const height = host.clientHeight;
      if (!width || !height || (width === lastWidth && height === lastHeight)) return;
      lastWidth = width;
      lastHeight = height;
      active.resize(width, height);
      if (!active.location) void active.display(currentCfi.value || firstHref);
    });
    if (epubHost.value) resizeObserver.observe(epubHost.value);
  } catch (cause) {
    error.value = errorMessage(cause);
    loading.value = false;
  }
}

function searchParagraphs(): Array<{ label: string; chapter?: number; paragraphs: string[] }> {
  if (hasChapters.value) {
    return chapters.value.map((chapter, index) => ({
      label: chapter.title || t.value("beginning"),
      chapter: index,
      paragraphs: reflowParagraphs(chapter.lines),
    }));
  }
  return [{ label: t.value("fullText"), paragraphs: reflowParagraphs(fullTextLines.value) }];
}
function runTextSearch(query: string) {
  const needle = query.toLocaleLowerCase();
  const hits: SearchHit[] = [];
  for (const source of searchParagraphs()) {
    let chapterHits = 0;
    for (const paragraph of source.paragraphs) {
      const lower = paragraph.toLocaleLowerCase();
      let index = lower.indexOf(needle);
      while (index !== -1) {
        if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
        hits.push({
          label: source.label, chapter: source.chapter, hit: chapterHits,
          before: paragraph.slice(Math.max(0, index - 36), index),
          match: paragraph.slice(index, index + query.length),
          after: paragraph.slice(index + query.length, index + query.length + 60),
        });
        chapterHits += 1;
        index = lower.indexOf(needle, index + query.length);
      }
      if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
    }
    if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
  }
  searchHits.value = hits.slice(0, SEARCH_RESULT_LIMIT);
  searchTruncated.value = hits.length > SEARCH_RESULT_LIMIT;
  searchBusy.value = false;
}
async function runEpubSearch(query: string) {
  const book = epubBook.value;
  if (!book) return;
  const generation = ++epubSearchGeneration;
  searchBusy.value = true;
  const hits: SearchHit[] = [];
  const needle = query.toLocaleLowerCase();
  const sections: any[] = [];
  book.spine.each((section: any) => sections.push(section));
  for (const [sectionIndex, section] of sections.entries()) {
    if (generation !== epubSearchGeneration) return;
    let sectionHits = 0;
    try {
      await section.load(book.load.bind(book));
      const doc = section.document as Document | undefined;
      if (!doc) continue;
      const walker = doc.createTreeWalker(doc.body ?? doc, NodeFilter.SHOW_TEXT, {
        acceptNode: (node: Node) => node.parentElement && /^(script|style)$/i.test(node.parentElement.tagName)
          ? NodeFilter.FILTER_REJECT
          : NodeFilter.FILTER_ACCEPT,
      });
      let node: Node | null = walker.nextNode();
      while (node) {
        const text = node.textContent ?? "";
        const lower = text.toLocaleLowerCase();
        let index = lower.indexOf(needle);
        while (index !== -1) {
          if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
          const range = doc.createRange();
          range.setStart(node, index);
          range.setEnd(node, index + query.length);
          hits.push({
            label: tocLabelForHref(section.href),
            cfi: section.cfiFromRange(range),
            section: sectionIndex,
            hit: sectionHits,
            before: text.slice(Math.max(0, index - 36), index),
            match: text.slice(index, index + query.length),
            after: text.slice(index + query.length, index + query.length + 60),
          });
          sectionHits += 1;
          index = lower.indexOf(needle, index + query.length);
        }
        if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
        node = walker.nextNode();
      }
    } catch { /* An unreadable section does not abort the rest of the book. */ }
    if (hits.length >= SEARCH_RESULT_LIMIT + 1) break;
  }
  if (generation !== epubSearchGeneration) return;
  searchHits.value = hits.slice(0, SEARCH_RESULT_LIMIT);
  searchTruncated.value = hits.length > SEARCH_RESULT_LIMIT;
  searchBusy.value = false;
}
function submitSearch() {
  window.clearTimeout(searchTimer);
  const query = searchDraft.value.trim();
  searchQuery.value = query;
  searchHits.value = [];
  searchTruncated.value = false;
  if (!query) {
    if (isEpub.value) epubSearchGeneration += 1;
    searchBusy.value = false;
    clearEpubHighlights();
    return;
  }
  if (isEpub.value) { void runEpubSearch(query); return; }
  searchBusy.value = true;
  runTextSearch(query);
}
function onSearchInput() {
  if (isEpub.value) return;
  window.clearTimeout(searchTimer);
  searchTimer = window.setTimeout(submitSearch, 220);
}
function openPanel(name: Panel) {
  settingsOpen.value = false;
  panel.value = name;
  if (!tocPinned.value) tocOpen.value = false;
  if (name === "search") void nextTick(() => searchInput.value?.focus());
}
function closePanel() { panel.value = null; }
function toggleSettings() {
  panel.value = null;
  settingsOpen.value = !settingsOpen.value;
}
function closeOverlays() { panel.value = null; settingsOpen.value = false; }
function clearEpubHighlights() {
  for (const node of epubHighlightNodes) {
    const parent = node.parentNode;
    if (!parent) continue;
    while (node.firstChild) parent.insertBefore(node.firstChild, node);
    parent.removeChild(node);
  }
  epubHighlightNodes.length = 0;
}
async function highlightCfi(hit?: SearchHit) {
  clearEpubHighlights();
  const query = searchQuery.value.trim().toLocaleLowerCase();
  if (!query) return;
  const contents: any[] = (rendition.value?.getContents() as any) ?? [];
  for (const content of contents) {
    if (hit?.section !== undefined && content.sectionIndex !== hit.section) continue;
    const doc = content.document as Document;
    const walker = doc.createTreeWalker(doc.body ?? doc, NodeFilter.SHOW_TEXT, {
      acceptNode: (node: Node) => node.parentElement && /^(script|style)$/i.test(node.parentElement.tagName)
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
    });
    let ordinal = 0;
    let node: Node | null = walker.nextNode();
    while (node) {
      const text = node.textContent ?? "";
      const lower = text.toLocaleLowerCase();
      let index = lower.indexOf(query);
      while (index !== -1) {
        if (ordinal === (hit?.hit ?? 0)) {
          try {
            const range = doc.createRange();
            range.setStart(node, index);
            range.setEnd(node, index + query.length);
            const mark = doc.createElement("mark");
            mark.style.setProperty("background", tokens.value.hit, "important");
            mark.style.setProperty("color", "inherit", "important");
            range.surroundContents(mark);
            epubHighlightNodes.push(mark);
          } catch { /* The text node changed while rendering. */ }
          return;
        }
        ordinal += 1;
        index = lower.indexOf(query, index + query.length);
      }
      node = walker.nextNode();
    }
  }
}
async function jumpToHit(hit: SearchHit) {
  if (isEpub.value) {
    closePanel();
    if (!hit.cfi || !rendition.value) return;
    try {
      await rendition.value.display(hit.cfi);
      await nextTick();
      await highlightCfi(hit);
    } catch { flashNotice(t.value("searchFailed")); }
    return;
  }
  closePanel();
  const chapter = typeof hit.chapter === "number" ? hit.chapter : chapterIndex.value;
  if (textMode.value === "original") {
    textMode.value = "smart";
    flashNotice(t.value("searchSwitchedSmart"));
  }
  if (effectiveMode.value === "paged") {
    chapterIndex.value = chapter;
    textPageIndex.value = 0;
    await nextTick();
    updatePageMetrics();
    updateTextPages();
    const content = pagedContent.value;
    const mark = content?.querySelector<HTMLElement>(`mark[data-hit="${hit.hit ?? 0}"]`);
    if (content && mark) {
      const page = Math.round((mark.getBoundingClientRect().left - content.getBoundingClientRect().left) / Math.max(1, pagedWidth.value + pageGutter));
      setTextPage(page);
    } else {
      flashNotice(t.value("searchNoLocation"));
    }
    return;
  }
  chapterIndex.value = chapter;
  setupScrollWindow(chapter);
  await nextTick();
  const mark = textScroll.value?.querySelector(`mark[data-hit="${hit.hit ?? 0}"]`);
  if (mark) mark.scrollIntoView({ block: "center" });
  else flashNotice(t.value("searchNoLocation"));
  updateTextRatio();
}
async function jumpToTextPosition(chapter: number, ratio: number) {
  if (!hasChapters.value) {
    if (effectiveMode.value === "paged") {
      await nextTick();
      updatePageMetrics();
      updateTextPages();
      setTextPage(Math.round(clampRatio(ratio) * (textPageCount.value - 1)));
    } else if (textScroll.value) {
      textScroll.value.scrollTop = clampRatio(ratio) * Math.max(0, textScroll.value.scrollHeight - textScroll.value.clientHeight);
      updateTextRatio();
    }
    saveTextProgress();
    return;
  }
  chapterIndex.value = Math.max(0, Math.min(chapters.value.length - 1, chapter));
  if (effectiveMode.value === "paged") {
    await nextTick();
    updatePageMetrics();
    updateTextPages();
    textPageIndex.value = snapPage(Math.round(clampRatio(ratio) * (textPageCount.value - 1)));
    textRatioValue.value = textRatio();
    saveTextProgress();
    return;
  }
  await scrollToChapter(chapterIndex.value, ratio);
  saveTextProgress();
}
function jumpToRow(row: { href?: string; index?: number }) {
  closePanel();
  if (!tocPinned.value) tocOpen.value = false;
  if (isEpub.value && row.href) {
    const view = rendition.value;
    if (view) void view.display(row.href).catch(() => flashNotice(t.value("bookmarkUnavailable")));
    return;
  }
  if (typeof row.index === "number") void goChapter(row.index);
}
function addBookmark() {
  const entry: StoredBookmark = isEpub.value
    ? { f: currentCfi.value, p: epubPercent.value, l: epubChapter.value.slice(0, 60) }
    : { c: hasChapters.value ? chapterIndex.value : undefined, r: Number(textRatio().toFixed(4)) };
  if (isEpub.value && !entry.f) { flashNotice(t.value("bookmarkUnavailable")); return; }
  const duplicate = bookmarks.value.some((item) => entry.f
    ? item.f === entry.f
    : item.c === entry.c && Math.abs((item.r ?? 0) - (entry.r ?? 0)) < 0.01);
  if (duplicate) { flashNotice(t.value("bookmarkExists")); return; }
  if (bookmarks.value.length >= 100) { flashNotice(t.value("bookmarkLimit")); return; }
  const next = [...bookmarks.value, entry];
  const bytes = new TextEncoder().encode(progressString(next)).length;
  if (bytes > 4_096) { flashNotice(t.value("bookmarkLimit")); return; }
  bookmarks.value = next;
  saveProgress();
  void persist();
  flashNotice(t.value("bookmarkAdded"));
}
function removeBookmark(index: number) {
  bookmarks.value = bookmarks.value.filter((_, itemIndex) => itemIndex !== index);
  saveProgress();
  void persist();
}
function jumpToBookmark(bookmark: StoredBookmark) {
  closePanel();
  if (isEpub.value) {
    const view = rendition.value;
    if (view && bookmark.f) void view.display(bookmark.f).catch(() => flashNotice(t.value("bookmarkUnavailable")));
    return;
  }
  void jumpToTextPosition(bookmark.c ?? chapterIndex.value, bookmark.r ?? 0);
}
async function epubNextPage(direction: 1 | -1) {
  const view = rendition.value;
  if (!view) return;
  try { await (direction > 0 ? view.next() : view.prev()); } catch { /* Boundary. */ }
}

function keydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.matches?.("input,select,textarea")) return;
  if (!props.preview && event.key === "F11") {
    event.preventDefault();
    void toggleFullscreen();
    return;
  }
  if (!props.preview && event.ctrlKey && event.key.toLocaleLowerCase() === "f") {
    event.preventDefault();
    openPanel("search");
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    if (settingsOpen.value) settingsOpen.value = false;
    else if (panel.value) panel.value = null;
    else if (isFullscreen.value || store.readerFullscreen) void exitFullscreen();
    else if (searchQuery.value) { searchQuery.value = ""; searchDraft.value = ""; searchHits.value = []; clearEpubHighlights(); }
    else emit("close");
    return;
  }
  if (target?.matches?.("button")) return;
  if (!props.preview && event.key === "Backspace") {
    event.preventDefault();
    toggleToc();
    return;
  }
  if (isEpub.value) {
    if (event.key === "ArrowRight") { event.preventDefault(); void epubChapterStep(1); return; }
    if (event.key === "ArrowLeft") { event.preventDefault(); void epubChapterStep(-1); return; }
    if (effectiveMode.value === "paged") {
      if (event.key === " " && event.shiftKey) { event.preventDefault(); void epubNextPage(-1); return; }
      if (["PageDown", "ArrowDown", " "].includes(event.key)) { event.preventDefault(); void epubNextPage(1); return; }
      if (["PageUp", "ArrowUp"].includes(event.key)) { event.preventDefault(); void epubNextPage(-1); return; }
      return;
    }
    if (event.key === " " && event.shiftKey) { event.preventDefault(); epubScrollBy(-0.85); return; }
    if (["PageDown", " "].includes(event.key)) { event.preventDefault(); epubScrollBy(0.85); return; }
    if (event.key === "PageUp") { event.preventDefault(); epubScrollBy(-0.85); return; }
    if (event.key === "ArrowDown") { event.preventDefault(); epubScrollBy(0.25); return; }
    if (event.key === "ArrowUp") { event.preventDefault(); epubScrollBy(-0.25); return; }
    return;
  }
  if (event.key === "ArrowRight") {
    if (hasChapters.value) { event.preventDefault(); void goChapter(chapterIndex.value + 1); }
    return;
  }
  if (event.key === "ArrowLeft") {
    if (hasChapters.value) { event.preventDefault(); void goChapter(chapterIndex.value - 1); }
    return;
  }
  if (effectiveMode.value === "paged") {
    if (event.key === " " && event.shiftKey) { event.preventDefault(); void prevTextPage(); return; }
    if (["PageDown", "ArrowDown", " "].includes(event.key)) { event.preventDefault(); void nextTextPage(); return; }
    if (["PageUp", "ArrowUp"].includes(event.key)) { event.preventDefault(); void prevTextPage(); return; }
    return;
  }
  if (event.key === " " && event.shiftKey) { event.preventDefault(); scrollText(-0.85); return; }
  if (["PageDown", " "].includes(event.key)) { event.preventDefault(); scrollText(0.85); return; }
  if (event.key === "PageUp") { event.preventDefault(); scrollText(-0.85); return; }
  if (event.key === "ArrowDown") { event.preventDefault(); scrollText(0.25); return; }
  if (event.key === "ArrowUp") { event.preventDefault(); scrollText(-0.25); }
}

function onStageResize() {
  const stage = stageElement.value;
  if (!stage || isEpub.value || !stage.clientWidth || !stage.clientHeight) return;
  window.clearTimeout(stageResizeTimer);
  stageResizeTimer = window.setTimeout(() => {
    if (effectiveMode.value === "paged") {
      const offset = capturePageOffset();
      updatePageMetrics();
      updateTextPages();
      restorePageOffset(offset);
      saveTextProgress();
    } else {
      const chapter = chapterIndex.value;
      const ratio = textRatio();
      updatePageMetrics();
      void scrollToChapter(chapter, ratio).then(saveTextProgress);
    }
  }, 80);
}

watch(theme, (value) => {
  writeStored(themeKey, value);
  broadcastPreference(themeKey, value);
  if (isEpub.value) applyEpubTheme();
});
watch([fontSize, lineHeight, textWidth, fontFamily], () => {
  if (isEpub.value) { applyEpubTheme(); saveEpubProgress(); return; }
  if (effectiveMode.value === "paged") {
    const offset = capturePageOffset();
    void nextTick(() => {
      updatePageMetrics();
      updateTextPages();
      restorePageOffset(offset);
      saveTextProgress();
    });
    return;
  }
  const chapter = chapterIndex.value;
  const ratio = textRatio();
  void nextTick(async () => {
    updatePageMetrics();
    await scrollToChapter(chapter, ratio);
    saveTextProgress();
  });
});
watch(textMode, () => {
  if (isEpub.value) return;
  if (effectiveMode.value === "paged") {
    const offset = capturePageOffset();
    void nextTick(() => {
      updatePageMetrics();
      updateTextPages();
      restorePageOffset(offset);
      saveTextProgress();
    });
    return;
  }
  const chapter = chapterIndex.value;
  const ratio = textRatio();
  void nextTick(async () => {
    await scrollToChapter(chapter, ratio);
    saveTextProgress();
  });
});

onMounted(async () => {
  window.addEventListener("keydown", keydown);
  document.addEventListener("visibilitychange", onVisibilityChange);
  window.addEventListener("blur", onWindowBlur);
  saveTimer = window.setInterval(() => void persist(), 30_000);
  stageResizeObserver = new ResizeObserver(onStageResize);
  if (stageElement.value) stageResizeObserver.observe(stageElement.value);
  // ADR-0028：接收其他窗口的偏好变更，实时应用到本窗口。
  unlistenPreferences = await listenPreferences(({ key, value }) => {
    if (key === modeKey) { mode.value = value === "scroll" ? "scroll" : "paged"; return; }
    if (key === tocPinKey) { tocPinned.value = value === "1"; return; }
    if (key === spreadKey) { spread.value = value === "double" ? "double" : "single"; return; }
    if (key === themeKey && ["night", "warm", "paper"].includes(value)) theme.value = value as NovelTheme;
  });
  if (isEpub.value) void loadEpub();
  else void loadText();
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", keydown);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  window.removeEventListener("blur", onWindowBlur);
  unlistenPreferences?.();
  unlistenPreferences = undefined;
  window.clearInterval(saveTimer);
  window.clearTimeout(scrollSaveTimer);
  window.clearTimeout(searchTimer);
  window.clearTimeout(noticeTimer);
  window.clearTimeout(tocHideTimer);
  window.clearTimeout(stageResizeTimer);
  window.clearTimeout(chromeHideTimer);
  if (scrollRaf) window.cancelAnimationFrame(scrollRaf);
  epubSearchGeneration += 1;
  epubLocationsGeneration += 1;
  if (isCurrentSession() && !loading.value && !error.value) {
    saveProgress();
    void persist();
  }
  stageResizeObserver?.disconnect();
  stageResizeObserver = null;
  void exitFullscreen();
  store.setReaderFullscreen(false);
  resizeObserver?.disconnect();
  resizeObserver = null;
  clearEpubHighlights();
  try { rendition.value?.destroy(); } catch { /* Already disposed. */ }
  try { (epubBook.value as any)?.destroy?.(); } catch { /* Already disposed. */ }
  rendition.value = null;
  epubBook.value = null;
});
</script>

<template>
  <div ref="novelRoot" class="pv-novel" :class="{ 'is-preview': preview, 'is-immersive': isFullscreen, 'is-top-chrome': topChrome }" :style="themeStyle" @pointermove="onReaderPointerMove" @wheel.capture="onRootWheel">
    <aside v-if="!preview" class="pv-novel-toc" :class="{ 'is-open': tocVisible, 'is-pinned': tocPinned }" :aria-label="t('contents')" :aria-hidden="!tocOpen && !tocPinned" :inert="!tocOpen && !tocPinned" @mouseenter="showToc" @mouseleave="scheduleHideToc">
      <header class="pv-novel-toc-head">
        <div class="pv-novel-toc-book">
          <strong :title="bookTitle">{{ bookTitle }}</strong>
          <span v-if="bookAuthor">{{ bookAuthor }}</span>
        </div>
        <button class="pv-novel-icon" type="button" :aria-label="tocPinned ? t('unpinToc') : t('pinToc')" :title="tocPinned ? t('unpinToc') : t('pinToc')" @click="toggleTocPin"><PinOff v-if="tocPinned" :size="16" /><Pin v-else :size="16" /></button>
        <button v-if="!tocPinned" class="pv-novel-icon" type="button" :aria-label="t('close')" @click="tocOpen = false"><X :size="16" /></button>
      </header>
      <nav class="pv-novel-toc-list">
        <button v-for="(row, index) in contentRows" :key="index" type="button" class="pv-novel-toc-row" :class="{ 'is-active': isEpub ? normalizeHref(row.href ?? '') === currentHref : row.index === chapterIndex }" :style="{ paddingLeft: `${16 + (row.level ?? 0) * 14}px` }" @click="jumpToRow(row)">
          <span class="pv-novel-toc-label">{{ row.label }}</span>
          <span class="pv-novel-toc-page">{{ tocPageLabel(row) }}</span>
        </button>
        <p v-if="!contentRows.length" class="pv-novel-empty">{{ t("chaptersEmpty") }}</p>
      </nav>
    </aside>
    <div v-if="!tocPinned && !preview" class="pv-novel-toc-hotzone" aria-hidden="true" @mouseenter="showToc" />

    <div class="pv-novel-main">
      <header v-if="!preview" class="pv-novel-top" @pointerleave="scheduleChromeHide">
        <div class="pv-novel-top-left">
          <button class="pv-novel-icon" type="button" :aria-label="t('back')" @click="emit('close')"><ArrowLeft :size="19" /></button>
        </div>
        <div class="pv-novel-heading">
          <strong :title="bookTitle">{{ bookTitle }}</strong>
          <span>{{ chapterLabel }}</span>
        </div>
        <div class="pv-novel-actions">
          <button class="pv-novel-icon" type="button" :aria-label="isFullscreen ? t('exitFullscreen') : t('fullscreen')" :title="isFullscreen ? t('exitFullscreen') : t('fullscreen')" @click="toggleFullscreen"><Minimize2 v-if="isFullscreen" :size="17" /><Maximize2 v-else :size="17" /></button>
          <button class="pv-novel-icon" type="button" :aria-label="t('searchInBook')" :class="{ active: panel === 'search' }" @click="openPanel('search')"><Search :size="18" /></button>
          <button class="pv-novel-icon" type="button" :aria-label="t('bookmarks')" :class="{ active: panel === 'bookmarks' }" @click="openPanel('bookmarks')"><Bookmark :size="18" /></button>
          <button class="pv-novel-text-button" type="button" :aria-label="t('readingSettings')" @click="toggleSettings">Aa</button>
          <button class="pv-novel-icon" type="button" :aria-label="viewer ? t('close') : t('lockVault')" @click="viewer ? emit('close') : store.lock()"><X v-if="viewer" :size="17" /><LockKeyhole v-else :size="17" /></button>
        </div>
      </header>

      <div ref="stageElement" class="pv-novel-stage">
        <div ref="epubHost" class="pv-novel-epub" :class="{ 'is-hidden': !isEpub }" @wheel.prevent="onEpubWheel" />
        <template v-if="!isEpub">
          <div v-if="effectiveMode === 'paged'" class="pv-novel-paged" @wheel.prevent="onPagedWheel">
            <div class="pv-novel-paged-window" :style="pagedWindowStyle">
            <article ref="pagedContent" class="pv-novel-paged-content" :style="pagedContentStyle">
              <p v-if="textPreview?.truncated" class="pv-novel-alert">{{ t("textTruncated") }}</p>
              <p v-if="pagedModel.tooLarge" class="pv-novel-alert">{{ t("textTooLarge") }}</p>
              <h1 v-if="hasChapters" class="pv-novel-chapter-title">{{ chapterLabel }}</h1>
              <pre v-if="textMode === 'original' || pagedModel.tooLarge">{{ pagedModel.original }}</pre>
              <p v-for="(segments, index) in pagedModel.paragraphs" v-else :key="index" class="pv-novel-paragraph"><template v-for="(segment, segmentIndex) in segments" :key="segmentIndex"><mark v-if="segment.hit !== undefined" :data-hit="segment.hit">{{ segment.text }}</mark><template v-else>{{ segment.text }}</template></template></p>
            </article>
            </div>
          </div>
          <article v-else ref="textScroll" class="pv-novel-page pv-novel-scroll" :style="textStyle" @scroll="onTextScroll" @wheel.prevent="onScrollWheel">
            <div class="pv-novel-content">
              <p v-if="textPreview?.truncated" class="pv-novel-alert">{{ t("textTruncated") }}</p>
              <section v-for="section in scrollSections" :key="section.index" :ref="(element) => setSectionRef(section.index, element)" class="pv-novel-chapter-section">
                <h1 v-if="hasChapters" class="pv-novel-chapter-title">{{ section.title }}</h1>
                <p v-if="section.model.tooLarge" class="pv-novel-alert">{{ t("textTooLarge") }}</p>
                <pre v-if="textMode === 'original' || section.model.tooLarge">{{ section.model.original }}</pre>
                <p v-for="(segments, index) in section.model.paragraphs" v-else :key="index" class="pv-novel-paragraph"><template v-for="(segment, segmentIndex) in segments" :key="segmentIndex"><mark v-if="segment.hit !== undefined" :data-hit="segment.hit">{{ segment.text }}</mark><template v-else>{{ segment.text }}</template></template></p>
              </section>
            </div>
          </article>
        </template>
        <div v-if="loading" class="pv-novel-state pv-novel-overlay" role="status"><LoaderCircle :size="26" class="pv-spin" />{{ t("loading") }}</div>
        <div v-else-if="error" class="pv-novel-state pv-novel-overlay is-error" role="alert"><CircleAlert :size="30" /><strong>{{ t("documentError") }}</strong><p>{{ error }}</p><button class="pv-novel-action-button" type="button" @click="emit('close')">{{ t("back") }}</button></div>
      </div>

      <footer v-if="!preview && !loading && !error" class="pv-novel-bottom">
        <button class="pv-novel-bottom-turn" type="button" :aria-label="footerPrevLabel" :disabled="footerAtStart" @click="footerPrev"><ChevronLeft :size="18" /></button>
        <span class="pv-novel-progress-text">{{ chapterLabel }} · {{ pageLabel }}</span>
        <span class="pv-novel-progress-track"><i :style="{ width: `${bookPercent}%` }" /></span>
        <button class="pv-novel-bottom-turn" type="button" :aria-label="footerNextLabel" :disabled="footerAtEnd" @click="footerNext"><ChevronRight :size="18" /></button>
      </footer>
    </div>

    <div v-if="isFullscreen && !topChrome" class="pv-novel-immersive-hotzone is-top" @pointerenter="topChrome = true" />

    <div v-if="panel || settingsOpen" class="pv-novel-scrim" @click="closeOverlays" />
    <aside v-if="panel" class="pv-novel-panel" :aria-label="t(panel === 'search' ? 'searchInBook' : 'bookmarks')">
      <div class="pv-novel-tabs">
        <button type="button" :class="{ active: panel === 'search' }" :aria-current="panel === 'search' ? 'page' : undefined" @click="openPanel('search')">{{ t("searchInBook") }}</button>
        <button type="button" :class="{ active: panel === 'bookmarks' }" :aria-current="panel === 'bookmarks' ? 'page' : undefined" @click="openPanel('bookmarks')">{{ t("bookmarks") }}</button>
        <button class="pv-novel-icon pv-novel-panel-close" type="button" :aria-label="t('close')" @click="closePanel"><X :size="16" /></button>
      </div>

      <div v-if="panel === 'search'" class="pv-novel-panel-body">
        <div class="pv-novel-search">
          <Search :size="15" />
          <input ref="searchInput" v-model="searchDraft" type="search" :placeholder="t('searchInBook')" autocomplete="off" @input="onSearchInput" @keydown.enter.prevent="submitSearch" />
          <button v-if="searchDraft" class="pv-novel-icon" type="button" :aria-label="t('close')" @click="searchDraft = ''; submitSearch()"><X :size="14" /></button>
          <button class="pv-novel-icon" type="button" :aria-label="t('searchInBook')" @click="submitSearch"><Search :size="14" /></button>
        </div>
        <div class="pv-novel-search-status" role="status"><span>{{ searchStatus }}</span><span v-if="searchTruncated">{{ t("searchLimit") }}</span></div>
        <button v-for="(hit, index) in searchHits" :key="index" type="button" class="pv-novel-result" @click="jumpToHit(hit)">
          <strong>{{ hit.label }}</strong>
          <span>{{ hit.before }}<mark>{{ hit.match }}</mark>{{ hit.after }}</span>
        </button>
        <p v-if="!searchBusy && searchQuery && !searchHits.length" class="pv-novel-empty">{{ t("searchEmpty") }}</p>
      </div>

      <div v-else class="pv-novel-panel-body">
        <div class="pv-novel-panel-actions">
          <button class="pv-novel-action-button" type="button" @click="addBookmark"><Bookmark :size="15" />{{ t("addBookmark") }}</button>
          <span class="pv-novel-count">{{ bookmarks.length }} / 100</span>
        </div>
        <p v-if="notice" class="pv-novel-notice" role="status">{{ notice }}</p>
        <div v-for="row in bookmarkRows" :key="row.index" class="pv-novel-bookmark">
          <button type="button" class="pv-novel-bookmark-main" @click="jumpToBookmark(bookmarks[row.index] ?? {})">
            <strong>{{ row.label }}</strong>
            <span>{{ row.percent }}%</span>
          </button>
          <button class="pv-novel-icon" type="button" :aria-label="t('removeBookmark')" @click="removeBookmark(row.index)"><Trash2 :size="15" /></button>
        </div>
        <p v-if="!bookmarks.length" class="pv-novel-empty">{{ t("bookmarksEmpty") }}</p>
      </div>
    </aside>

    <section v-if="settingsOpen" class="pv-novel-settings" :aria-label="t('readingSettings')">
      <header><strong>{{ t("readingSettings") }}</strong><button class="pv-novel-icon" type="button" :aria-label="t('close')" @click="settingsOpen = false"><X :size="16" /></button></header>
      <div class="pv-novel-theme-row">
        <button v-for="item in themeChoices" :key="item" type="button" class="pv-novel-theme-swatch" :class="{ selected: theme === item }" :aria-pressed="theme === item" :style="{ background: themeTokens[item].paper, color: themeTokens[item].ink, borderColor: theme === item ? themeTokens[item].accent : themeTokens[item].border }" @click="theme = item">
          <b>Aa</b><span>{{ t(item === "night" ? "themeNight" : item === "warm" ? "themeWarm" : "themePaper") }}</span>
        </button>
      </div>
      <div class="pv-novel-setting">
        <span>{{ t("readingMode") }}</span>
        <div class="pv-novel-segments">
          <button type="button" :class="{ active: mode === 'paged' }" :aria-pressed="mode === 'paged'" @click="setMode('paged')">{{ t("modePaged") }}</button>
          <button type="button" :class="{ active: mode === 'scroll' }" :aria-pressed="mode === 'scroll'" @click="setMode('scroll')">{{ t("modeScroll") }}</button>
        </div>
      </div>
      <div v-if="effectiveMode === 'paged'" class="pv-novel-setting">
        <span>{{ t("pageLayout") }}</span>
        <div class="pv-novel-segments">
          <button type="button" :class="{ active: spread === 'single' }" :aria-pressed="spread === 'single'" @click="setSpread('single')">{{ t("singlePage") }}</button>
          <button type="button" :class="{ active: spread === 'double' }" :aria-pressed="spread === 'double'" @click="setSpread('double')">{{ t("doublePage") }}</button>
        </div>
      </div>
      <label class="pv-novel-setting"><span>{{ t("fontSize") }}</span><input v-model.number="fontSize" type="range" min="14" max="32" step="1" /><b>{{ fontSize }}</b></label>
      <label class="pv-novel-setting"><span>{{ t("lineHeight") }}</span><input v-model.number="lineHeight" type="range" min="1.2" max="2.4" step="0.1" /><b>{{ lineHeight.toFixed(1) }}</b></label>
      <label class="pv-novel-setting">
        <span>{{ t("fontFamily") }}</span>
        <SelectMenu :model-value="fontFamily" :options="fontFamilyOptions" :aria-label="t('fontFamily')" @update:model-value="selectFontFamily" />
      </label>
      <label v-if="!isEpub" class="pv-novel-setting">
        <span>{{ t("encoding") }}</span>
        <SelectMenu :model-value="encoding" :options="encodingOptions" :aria-label="t('encoding')" @update:model-value="selectEncoding" />
      </label>
      <div v-if="!isEpub" class="pv-novel-setting">
        <span>{{ t("textWidth") }}</span>
        <div class="pv-novel-segments">
          <button v-for="option in widthChoices" :key="option" type="button" :class="{ active: textWidth === option }" :aria-pressed="textWidth === option" @click="textWidth = option">{{ t(option === "narrow" ? "widthNarrow" : option === "wide" ? "widthWide" : "widthStandard") }}</button>
        </div>
      </div>
      <div v-if="!isEpub" class="pv-novel-setting">
        <span>{{ t("paragraphMode") }}</span>
        <div class="pv-novel-segments">
          <button type="button" :class="{ active: textMode === 'smart' }" :aria-pressed="textMode === 'smart'" @click="textMode = 'smart'">{{ t("smartParagraph") }}</button>
          <button type="button" :class="{ active: textMode === 'original' }" :aria-pressed="textMode === 'original'" @click="textMode = 'original'">{{ t("originalLines") }}</button>
        </div>
      </div>
      <div class="pv-novel-setting">
        <span>{{ t("fullscreen") }}</span>
        <button class="pv-novel-action-button" type="button" @click="toggleFullscreen">{{ t("fullscreen") }}</button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.pv-novel { position: relative; display: flex; flex: 1; flex-direction: row; min-width: 0; min-height: 0; overflow: hidden; color: var(--nv-ink); background: var(--nv-paper); }
.pv-novel-main { position: relative; display: flex; flex: 1; min-width: 0; min-height: 0; overflow: hidden; flex-direction: column; background: var(--nv-paper); }
.pv-novel-toc { position: absolute; top: 0; bottom: 0; left: 0; z-index: 20; display: flex; width: 280px; flex-direction: column; border-right: 1px solid var(--nv-border); border-radius: 0 12px 12px 0; background: var(--nv-surface); box-shadow: 12px 0 30px rgb(0 0 0 / 14%); opacity: 0; visibility: hidden; transform: translateX(-100%); transition: transform .18s ease, opacity .14s ease, visibility 0s linear .18s; }
.pv-novel-toc.is-open { opacity: 1; visibility: visible; transform: translateX(0); transition: transform .18s ease, opacity .14s ease; }
.pv-novel-toc.is-pinned { position: relative; top: auto; bottom: auto; left: auto; z-index: auto; flex: 0 0 280px; border-radius: 0; opacity: 1; visibility: visible; transform: none; box-shadow: none; }
.pv-novel-toc:not(.is-open):not(.is-pinned) { pointer-events: none; }
.pv-novel-toc-hotzone { position: absolute; top: 0; bottom: 0; left: 0; z-index: 19; width: 12px; }
.pv-novel-toc-head { display: flex; align-items: center; gap: 4px; min-height: 58px; padding: 10px 10px 8px 16px; border-bottom: 1px solid var(--nv-border); }
.pv-novel-toc-book { min-width: 0; flex: 1; }
.pv-novel-toc-book strong, .pv-novel-toc-book span { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pv-novel-toc-book strong { color: var(--nv-ink); font-size: 12px; font-weight: 600; }
.pv-novel-toc-book span { margin-top: 2px; color: var(--nv-secondary); font-size: 10px; }
.pv-novel-toc-list { flex: 1; min-height: 0; padding: 8px; overflow: auto; scrollbar-color: color-mix(in srgb, var(--nv-ink) 20%, transparent) transparent; }
.pv-novel-toc-row { display: flex; width: 100%; align-items: center; gap: 8px; padding: 9px 10px; border: 0; border-radius: 7px; color: var(--nv-secondary); background: transparent; text-align: left; font-size: 11px; cursor: pointer; }
.pv-novel-toc-row:hover { color: var(--nv-ink); background: color-mix(in srgb, var(--nv-accent) 10%, transparent); }
.pv-novel-toc-row.is-active { color: var(--nv-accent); background: color-mix(in srgb, var(--nv-accent) 12%, transparent); }
.pv-novel-toc-label { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pv-novel-toc-page { flex: none; color: var(--nv-secondary); font-size: 10px; font-variant-numeric: tabular-nums; }
.pv-novel-top { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; min-height: 54px; padding: 0 12px; border-bottom: 1px solid var(--nv-border); background: color-mix(in srgb, var(--nv-paper) 94%, var(--nv-ink) 6%); }
.pv-novel-top-left { display: flex; justify-content: flex-start; }
.pv-novel-heading { min-width: 0; text-align: center; }
.pv-novel-heading strong, .pv-novel-heading span { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pv-novel-heading strong { color: var(--nv-ink); font-size: 12px; font-weight: 600; }
.pv-novel-heading span { margin-top: 2px; color: var(--nv-secondary); font-size: 10px; }
.pv-novel-actions { display: flex; align-items: center; justify-content: flex-end; gap: 2px; }
.pv-novel-icon { display: inline-grid; width: 30px; height: 30px; flex: none; place-items: center; padding: 0; border: 0; border-radius: 8px; color: var(--nv-secondary); background: transparent; cursor: pointer; }
.pv-novel-icon:hover, .pv-novel-icon.active { color: var(--nv-accent); background: color-mix(in srgb, var(--nv-accent) 12%, transparent); }
.pv-novel-icon:disabled { opacity: .35; cursor: default; }
.pv-novel-text-button { width: 32px; height: 30px; border: 0; border-radius: 8px; color: var(--nv-secondary); background: transparent; font-size: 15px; font-weight: 600; cursor: pointer; }
.pv-novel-text-button:hover { color: var(--nv-accent); background: color-mix(in srgb, var(--nv-accent) 12%, transparent); }
.pv-novel-stage { position: relative; display: flex; flex: 1; min-width: 0; min-height: 0; overflow: hidden; background: var(--nv-paper); }
.pv-novel-state { display: flex; flex: 1; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 40px; color: var(--nv-secondary); text-align: center; }
.pv-novel-overlay { position: absolute; inset: 0; z-index: 3; background: var(--nv-paper); }
.pv-novel-epub.is-hidden { display: none; }
.pv-novel-state.is-error strong { color: var(--nv-ink); font-size: 18px; }
.pv-novel-state.is-error p { max-width: 560px; margin: 0; font-size: 12px; line-height: 1.7; }
.pv-novel-action-button { display: inline-flex; align-items: center; gap: 6px; min-height: 32px; margin-top: 6px; padding: 0 12px; border: 1px solid var(--nv-border); border-radius: 8px; color: var(--nv-ink); background: var(--nv-surface); font-size: 11px; cursor: pointer; }
.pv-novel-page { flex: 1; min-height: 0; overflow: auto; color: var(--nv-ink); background: var(--nv-paper); scrollbar-color: color-mix(in srgb, var(--nv-ink) 20%, transparent) transparent; }
.pv-novel-content { width: min(100%, var(--nv-width, 760px)); margin: 0 auto; padding: 54px 34px 110px; font-size: inherit; line-height: inherit; }
.pv-novel-paged { display: flex; flex: 1; min-width: 0; min-height: 0; justify-content: center; padding: 28px 24px; overflow: hidden; }
.pv-novel-paged-window { position: relative; flex: none; overflow: hidden; }
.pv-novel-paged-content { width: var(--nv-spread-width); height: var(--nv-page-height); column-width: var(--nv-page-width); column-gap: var(--nv-page-gutter); column-fill: auto; color: var(--nv-ink); transition: transform .18s ease; }
.pv-novel-paged-content pre { margin: 0; color: var(--nv-ink); font: inherit; white-space: pre-wrap; overflow-wrap: anywhere; }
.pv-novel-paged-content mark { padding: 0 .04em; border-radius: 2px; color: inherit; background: var(--nv-hit); }
.pv-novel-chapter-section + .pv-novel-chapter-section { margin-top: 36px; }
.pv-novel-chapter-title { margin: 6px 0 40px; color: var(--nv-ink); font-size: 1.55em; font-weight: 650; line-height: 1.35; text-align: center; letter-spacing: .01em; }
.pv-novel-paragraph { margin: 0 0 .9em; text-align: justify; text-indent: 2em; overflow-wrap: anywhere; }
.pv-novel-page pre { margin: 0; color: var(--nv-ink); font: inherit; white-space: pre-wrap; overflow-wrap: anywhere; }
.pv-novel-page mark { padding: 0 .04em; border-radius: 2px; color: inherit; background: var(--nv-hit); }
.pv-novel-alert { margin: 0 0 20px; padding: 9px 12px; border: 1px solid var(--nv-border); border-radius: 8px; color: var(--nv-secondary); background: var(--nv-surface); font-size: 11px; }
.pv-novel-epub { flex: 1; min-width: 0; min-height: 0; background: var(--nv-paper); }
.pv-novel-epub :deep(iframe) { border: 0; }
.pv-novel-bottom { display: flex; align-items: center; gap: 8px; min-height: 46px; padding: 0 6px; border-top: 1px solid var(--nv-border); color: var(--nv-secondary); background: color-mix(in srgb, var(--nv-paper) 94%, var(--nv-ink) 6%); font-size: 10px; }
.pv-novel-bottom-turn { display: grid; place-items: center; width: 72px; min-width: 72px; align-self: stretch; padding: 0; border: 0; border-radius: 0; color: var(--nv-secondary); background: transparent; cursor: pointer; }
.pv-novel-bottom-turn:hover:not(:disabled) { color: var(--nv-ink); background: color-mix(in srgb, var(--nv-accent) 12%, transparent); }
.pv-novel-bottom-turn:disabled { opacity: .3; cursor: default; }
.pv-novel.is-immersive .pv-novel-top { position: absolute; top: 0; left: 0; right: 0; z-index: 30; visibility: visible; border-bottom: 1px solid var(--nv-border); background: var(--nv-surface); transition: transform .2s ease, opacity .2s ease, visibility 0s; }
.pv-novel.is-immersive .pv-novel-bottom { display: none; }
.pv-novel.is-immersive:not(.is-top-chrome) .pv-novel-top { opacity: 0; visibility: hidden; pointer-events: none; transform: translateY(-100%); transition: transform .2s ease, opacity .2s ease, visibility 0s linear .2s; }
.pv-novel-immersive-hotzone { position: absolute; top: 0; left: 0; right: 0; z-index: 40; height: 18px; }
.pv-novel-progress-text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
.pv-novel-progress-track { display: block; width: 120px; height: 2px; flex: 1; overflow: hidden; border-radius: 2px; background: color-mix(in srgb, var(--nv-ink) 12%, transparent); }
.pv-novel-progress-track > i { display: block; height: 100%; border-radius: inherit; background: var(--nv-accent); transition: width .2s ease; }
.pv-novel-scrim { position: absolute; inset: 54px 0 0; z-index: 5; background: rgb(0 0 0 / 12%); }
.pv-novel-panel { position: absolute; top: 54px; right: 0; bottom: 0; z-index: 6; display: flex; width: min(340px, 88vw); flex-direction: column; border-left: 1px solid var(--nv-border); background: var(--nv-surface); box-shadow: -12px 0 30px rgb(0 0 0 / 12%); }
.pv-novel-tabs { display: flex; align-items: center; gap: 2px; padding: 8px 8px 0; border-bottom: 1px solid var(--nv-border); }
.pv-novel-tabs > button:not(.pv-novel-icon) { flex: 1; padding: 9px 4px; border: 0; border-bottom: 2px solid transparent; color: var(--nv-secondary); background: transparent; font-size: 11px; cursor: pointer; }
.pv-novel-tabs > button.active { color: var(--nv-accent); border-bottom-color: var(--nv-accent); }
.pv-novel-panel-close { margin-left: 2px; }
.pv-novel-panel-body { flex: 1; min-height: 0; padding: 12px; overflow: auto; }
.pv-novel-empty { padding: 20px 8px; color: var(--nv-secondary); font-size: 11px; text-align: center; }
.pv-novel-search { display: flex; align-items: center; gap: 7px; padding: 0 10px; border: 1px solid var(--nv-border); border-radius: 9px; color: var(--nv-secondary); background: var(--nv-paper); }
.pv-novel-search input { width: 100%; min-width: 0; height: 34px; border: 0; outline: 0; color: var(--nv-ink); background: transparent; font: inherit; }
.pv-novel-search-status { display: flex; justify-content: space-between; gap: 8px; padding: 10px 2px 6px; color: var(--nv-secondary); font-size: 10px; }
.pv-novel-result { display: block; width: 100%; margin: 2px 0; padding: 10px; border: 0; border-radius: 8px; color: var(--nv-secondary); background: transparent; text-align: left; font-size: 11px; cursor: pointer; }
.pv-novel-result:hover { background: color-mix(in srgb, var(--nv-accent) 9%, transparent); }
.pv-novel-result strong { display: block; margin-bottom: 4px; color: var(--nv-ink); font-size: 11px; }
.pv-novel-result span { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-height: 1.6; }
.pv-novel-result mark { color: var(--nv-ink); background: var(--nv-hit); }
.pv-novel-panel-actions { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-bottom: 8px; }
.pv-novel-count { color: var(--nv-secondary); font-size: 10px; font-variant-numeric: tabular-nums; }
.pv-novel-notice { margin: 4px 0 8px; padding: 8px 10px; border-radius: 7px; color: var(--nv-accent); background: color-mix(in srgb, var(--nv-accent) 10%, transparent); font-size: 10px; }
.pv-novel-bookmark { display: flex; align-items: center; gap: 4px; margin: 2px 0; border-radius: 8px; }
.pv-novel-bookmark:hover { background: color-mix(in srgb, var(--nv-accent) 8%, transparent); }
.pv-novel-bookmark-main { display: flex; flex: 1; min-width: 0; flex-direction: column; gap: 3px; padding: 9px 8px; border: 0; color: var(--nv-secondary); background: transparent; text-align: left; font-size: 10px; cursor: pointer; }
.pv-novel-bookmark-main strong { overflow: hidden; color: var(--nv-ink); font-size: 11px; text-overflow: ellipsis; white-space: nowrap; }
.pv-novel-settings { position: absolute; top: 62px; right: 14px; z-index: 9; width: min(320px, calc(100% - 28px)); padding: 14px; border: 1px solid var(--nv-border); border-radius: 12px; background: var(--nv-surface); box-shadow: 0 16px 40px rgb(0 0 0 / 18%); }
.pv-novel-settings header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
.pv-novel-settings header strong { color: var(--nv-ink); font-size: 13px; }
.pv-novel-theme-row { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-bottom: 14px; }
.pv-novel-theme-swatch { display: flex; min-height: 64px; flex-direction: column; align-items: center; justify-content: center; gap: 3px; padding: 6px; border: 1px solid; border-radius: 10px; font-size: 10px; cursor: pointer; }
.pv-novel-theme-swatch b { font-size: 19px; line-height: 1; }
.pv-novel-theme-swatch.selected { box-shadow: 0 0 0 1px var(--nv-accent); }
.pv-novel-setting { display: flex; align-items: center; gap: 10px; min-height: 34px; color: var(--nv-secondary); font-size: 10px; }
.pv-novel-setting > span { width: 48px; flex: none; }
.pv-novel-setting input[type="range"] { min-width: 0; flex: 1; accent-color: var(--nv-accent); }
.pv-novel-setting b { width: 28px; color: var(--nv-ink); text-align: right; font-size: 10px; font-variant-numeric: tabular-nums; }
.pv-novel-setting .ui-select { flex: 1; min-width: 0; }
.pv-novel-segments { display: flex; flex: 1; gap: 3px; }
.pv-novel-segments button { flex: 1; padding: 6px 4px; border: 1px solid var(--nv-border); border-radius: 6px; color: var(--nv-secondary); background: transparent; font-size: 10px; cursor: pointer; }
.pv-novel-segments button.active { color: var(--nv-accent); border-color: var(--nv-accent); background: color-mix(in srgb, var(--nv-accent) 10%, transparent); }
.pv-spin { animation: pv-novel-spin .9s linear infinite; }
@keyframes pv-novel-spin { to { transform: rotate(360deg); } }
</style>