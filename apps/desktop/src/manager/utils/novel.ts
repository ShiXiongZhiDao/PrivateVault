export interface NovelChapter {
  title: string;
  lines: string[];
}

export type TextMode = "smart" | "original";
export type TextWidth = "narrow" | "standard" | "wide";

export const MAX_SMART_PARAGRAPHS = 4_000;

const MAX_HEADING_CHARS = 80;

const headingPatterns = [
  /^第\s*[0-9零〇一二三四五六七八九十百千万两]+\s*[章节回卷部篇集]/,
  /^chapter\s+[0-9ivxlcdm]+(?=\b|[:：.、-])/i,
  /^part\s+[0-9ivxlcdm]+(?=\b|[:：.、-])/i,
  /^(?:prologue|epilogue)(?=\b|[:：.、-])/i,
  /^(?:序章|楔子|引子|前言|序言|后记|尾声|番外(?:篇)?)(?=\s|$|[:：、.．-])/,
  /^卷\s*[0-9零〇一二三四五六七八九十百千万两]+/,
];

export function splitLines(text: string): string[] {
  return text.replace(/\r\n?/g, "\n").split("\n");
}

export function isChapterHeading(line: string): boolean {
  const text = line.trim();
  if (!text || text.length > MAX_HEADING_CHARS) return false;
  return headingPatterns.some((pattern) => pattern.test(text));
}

export function parseNovel(text: string): NovelChapter[] {
  const chapters: NovelChapter[] = [];
  let preface: string[] = [];
  let current: NovelChapter | null = null;
  for (const line of splitLines(text)) {
    if (isChapterHeading(line)) {
      if (current) chapters.push(current);
      current = { title: line.trim(), lines: [] };
    } else if (current) {
      current.lines.push(line);
    } else {
      preface.push(line);
    }
  }
  if (current) chapters.push(current);

  const populated = chapters.filter((chapter) => chapter.lines.some((line) => line.trim().length > 0));
  if (populated.length < 2) return [];
  if (preface.some((line) => line.trim().length > 0)) {
    populated.unshift({ title: "", lines: preface });
  }
  return populated;
}

export function joinWrappedLines(lines: string[]): string {
  let result = "";
  for (const raw of lines) {
    const line = raw.trim();
    if (!line) continue;
    if (!result) {
      result = line;
      continue;
    }
    const needsSpace = /[A-Za-z0-9)\]}"'.,;:!?]$/.test(result) && /^[A-Za-z0-9(\["']/.test(line);
    result += (needsSpace ? " " : "") + line;
  }
  return result;
}

export function reflowParagraphs(lines: string[]): string[] {
  if (!lines.some((line) => !line.trim())) {
    return lines.map((line) => line.trim()).filter(Boolean);
  }
  const paragraphs: string[] = [];
  let group: string[] = [];
  for (const line of lines) {
    if (line.trim()) {
      group.push(line);
      continue;
    }
    if (group.length) {
      paragraphs.push(joinWrappedLines(group));
      group = [];
    }
  }
  if (group.length) paragraphs.push(joinWrappedLines(group));
  return paragraphs;
}

export function estimateCharsPerPage(input: {
  width: number;
  height: number;
  fontSize: number;
  lineHeight: number;
}): number {
  const usableWidth = Math.max(120, input.width - 16);
  const charsPerLine = Math.max(6, Math.floor(usableWidth / Math.max(8, input.fontSize)));
  const lines = Math.max(4, Math.floor(Math.max(80, input.height) / Math.max(10, input.fontSize * input.lineHeight)));
  return Math.max(80, Math.round(charsPerLine * lines * 0.82));
}

export function estimatedTotalPages(totalChars: number, charsPerPage: number): number {
  return Math.max(1, Math.ceil(Math.max(0, totalChars) / Math.max(1, charsPerPage)));
}

export function estimatedPageStarts(charCounts: number[], charsPerPage: number): number[] {
  if (!charCounts.length) return [1];
  const perPage = Math.max(1, charsPerPage);
  const starts: number[] = [];
  let cumulative = 0;
  for (const count of charCounts) {
    starts.push(1 + Math.floor(cumulative / perPage));
    cumulative += Math.max(0, count);
  }
  return starts;
}

export function scrollWindowAround(index: number, count: number, radius: number): [number, number] {
  if (count <= 0) return [0, 0];
  const clamped = Math.max(0, Math.min(count - 1, index));
  return [Math.max(0, clamped - radius), Math.min(count - 1, clamped + radius)];
}