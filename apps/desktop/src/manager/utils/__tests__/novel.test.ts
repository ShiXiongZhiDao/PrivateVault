import { describe, expect, it } from "vitest";
import {
  estimateCharsPerPage, estimatedPageStarts, estimatedTotalPages, isChapterHeading,
  joinWrappedLines, parseNovel, reflowParagraphs, scrollWindowAround, splitLines,
} from "../novel";

describe("isChapterHeading", () => {
  it("recognizes common Chinese and English headings", () => {
    expect(isChapterHeading("第一章 山路")).toBe(true);
    expect(isChapterHeading("第 12 节")).toBe(true);
    expect(isChapterHeading("卷三")).toBe(true);
    expect(isChapterHeading("Chapter 4: The Lake")).toBe(true);
    expect(isChapterHeading("prologue")).toBe(true);
    expect(isChapterHeading("番外篇 夏日")).toBe(true);
  });

  it("rejects prose and overlong lines", () => {
    expect(isChapterHeading("他翻开了第一章。")).toBe(false);
    expect(isChapterHeading(`${"很长的标题".repeat(20)}`)).toBe(false);
    expect(isChapterHeading("Chapter one")).toBe(false);
  });
});

describe("parseNovel", () => {
  it("splits chapters and keeps preface content", () => {
    const chapters = parseNovel("书名\n作者\n\n第一章 起点\n第一段\n\n第二章 终点\n第二段");
    expect(chapters.map((chapter) => chapter.title)).toEqual(["", "第一章 起点", "第二章 终点"]);
    expect(chapters[0]?.lines.join("")).toContain("书名");
    expect(chapters[1]?.lines.join("")).toContain("第一段");
  });

  it("requires at least two populated chapters", () => {
    expect(parseNovel("第一章 起点\n只有一章")).toEqual([]);
    expect(parseNovel("没有章节的普通文本\n第二行")).toEqual([]);
    expect(parseNovel("第一章 空\n第二章 也空\n")).toEqual([]);
  });

  it("normalizes CRLF and drops empty chapters", () => {
    const chapters = parseNovel("Chapter 1\r\nA\r\nChapter 2\r\nB\r\nChapter 3\r\n");
    expect(chapters).toHaveLength(2);
    expect(chapters[0]?.lines).toEqual(["A"]);
    expect(chapters[1]?.lines).toEqual(["B"]);
  });
});

describe("reflowParagraphs", () => {
  it("joins hard-wrapped lines when blank lines delimit paragraphs", () => {
    expect(reflowParagraphs(["The road descended", "through the pines.", "", "We parked."]))
      .toEqual(["The road descended through the pines.", "We parked."]);
  });

  it("joins Chinese wrapped lines without spaces", () => {
    expect(reflowParagraphs(["夜里下过雨，", "山路有些湿滑。", "", "我们放慢了脚步。"]))
      .toEqual(["夜里下过雨，山路有些湿滑。", "我们放慢了脚步。"]);
  });

  it("treats each non-empty line as a paragraph when no blank lines exist", () => {
    expect(reflowParagraphs(["第一段", "", "第二段"])).toEqual(["第一段", "第二段"]);
    expect(reflowParagraphs(["第一段", "第二段"])).toEqual(["第一段", "第二段"]);
  });
});

describe("page estimates", () => {
  it("estimates chars per page within a sane range", () => {
    const chars = estimateCharsPerPage({ width: 760, height: 600, fontSize: 19, lineHeight: 1.8 });
    expect(chars).toBeGreaterThan(300);
    expect(chars).toBeLessThan(3000);
    const smaller = estimateCharsPerPage({ width: 620, height: 400, fontSize: 24, lineHeight: 2 });
    expect(smaller).toBeLessThan(chars);
  });

  it("maps chapter starts to estimated pages", () => {
    expect(estimatedPageStarts([1000, 1000, 1000], 1000)).toEqual([1, 2, 3]);
    expect(estimatedPageStarts([500, 1500], 1000)).toEqual([1, 1]);
    expect(estimatedPageStarts([], 1000)).toEqual([1]);
  });

  it("computes total pages and clamps to at least one", () => {
    expect(estimatedTotalPages(0, 1000)).toBe(1);
    expect(estimatedTotalPages(1000, 1000)).toBe(1);
    expect(estimatedTotalPages(1001, 1000)).toBe(2);
  });
});

describe("scrollWindowAround", () => {
  it("clamps the window at both ends", () => {
    expect(scrollWindowAround(0, 10, 1)).toEqual([0, 1]);
    expect(scrollWindowAround(5, 10, 1)).toEqual([4, 6]);
    expect(scrollWindowAround(9, 10, 1)).toEqual([8, 9]);
    expect(scrollWindowAround(3, 0, 1)).toEqual([0, 0]);
  });
});

describe("splitLines and joinWrappedLines", () => {
  it("normalizes line endings", () => {
    expect(splitLines("a\r\nb\rc\n")).toEqual(["a", "b", "c", ""]);
  });

  it("adds spaces only between Latin word boundaries", () => {
    expect(joinWrappedLines(["The road", "descended."])).toBe("The road descended.");
    expect(joinWrappedLines(["山路", "湿滑。"])).toBe("山路湿滑。");
  });
});