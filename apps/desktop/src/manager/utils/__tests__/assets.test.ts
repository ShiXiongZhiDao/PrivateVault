import { describe, expect, it } from "vitest";
import { assetCategory, downloadPercent, extensionOf, formatBytes, formatDate, readerKind, taskPercent } from "../assets";

describe("extensionOf", () => {
  it("lowercases the extension", () => {
    expect(extensionOf("Photo.JPG")).toBe("jpg");
    expect(extensionOf("archive.tar.gz")).toBe("gz");
    expect(extensionOf("no-extension")).toBe("no-extension");
  });
});

describe("assetCategory", () => {
  it("maps known extensions", () => {
    expect(assetCategory({ name: "photo.jpg", mime: "" })).toBe("image");
    expect(assetCategory({ name: "clip.mp4", mime: "" })).toBe("video");
    expect(assetCategory({ name: "comic.cbz", mime: "" })).toBe("comic");
    expect(assetCategory({ name: "book.epub", mime: "" })).toBe("novel");
    expect(assetCategory({ name: "notes.txt", mime: "" })).toBe("document");
    expect(assetCategory({ name: "track.flac", mime: "" })).toBe("audio");
    expect(assetCategory({ name: "bundle.zip", mime: "" })).toBe("archive");
  });

  it("falls back to mime prefixes for video and audio", () => {
    expect(assetCategory({ name: "blob.bin", mime: "video/mp4" })).toBe("video");
    expect(assetCategory({ name: "blob.bin", mime: "audio/mpeg" })).toBe("audio");
    expect(assetCategory({ name: "blob.bin", mime: "application/octet-stream" })).toBe("other");
  });

  it("stays aligned with the engine category list", () => {
    expect(assetCategory({ name: "scan.tiff", mime: "" })).toBe("other");
    expect(assetCategory({ name: "clip.hevc", mime: "" })).toBe("other");
    expect(assetCategory({ name: "notes.md", mime: "" })).toBe("other");
    expect(assetCategory({ name: "clip.m4v", mime: "" })).toBe("video");
    expect(assetCategory({ name: "voice.opus", mime: "" })).toBe("other");
  });
});

describe("readerKind", () => {
  it("classifies previewable assets", () => {
    expect(readerKind({ name: "photo.png", mime: "" })).toBe("image");
    expect(readerKind({ name: "doc.pdf", mime: "" })).toBe("pdf");
    expect(readerKind({ name: "comic.cbz", mime: "" })).toBe("cbz");
    expect(readerKind({ name: "book.epub", mime: "" })).toBe("epub");
    expect(readerKind({ name: "clip.mkv", mime: "" })).toBe("video");
    expect(readerKind({ name: "notes.txt", mime: "" })).toBe("text");
  });

  it("rejects unsupported containers", () => {
    expect(readerKind({ name: "comic.cbr", mime: "" })).toBe("unsupported");
    expect(readerKind({ name: "legacy.doc", mime: "" })).toBe("unsupported");
  });
});

describe("formatBytes", () => {
  it("uses binary units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1536)).toBe("2 KB");
    expect(formatBytes(1.5 * 1024 ** 3)).toBe("1.5 GB");
  });
});

describe("formatDate", () => {
  const stamp = 1_700_000_000;
  it("formats Chinese locales with 年", () => {
    expect(formatDate(stamp, "zh-CN", false)).toContain("年");
    expect(formatDate(stamp, "zh", false)).toContain("年");
  });
  it("formats English locales in Latin month names", () => {
    expect(formatDate(stamp, "en-US", false)).toMatch(/[A-Za-z]{3}/);
  });
});

describe("progress helpers", () => {
  it("clamps download percentages", () => {
    expect(downloadPercent(null)).toBe(0);
    expect(downloadPercent({ bytesDownloaded: 5, bytesTotal: 10 })).toBe(50);
    expect(downloadPercent({ bytesDownloaded: 20, bytesTotal: 10 })).toBe(100);
  });

  it("prefers byte progress for task percentages", () => {
    expect(taskPercent({ progress: { filesTotal: 4, filesDone: 2, bytesTotal: 0, bytesDone: 0 } })).toBe(50);
    expect(taskPercent({ progress: { filesTotal: 4, filesDone: 1, bytesTotal: 100, bytesDone: 25 } })).toBe(25);
  });
});