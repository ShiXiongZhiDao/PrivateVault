import { describe, expect, it } from "vitest";
import { makeZip } from "../../mock";
import { ZipArchive } from "../zip";

describe("ZipArchive validation", () => {
  it("accepts a normal archive", () => {
    const bytes = makeZip([{ name: "pages/1.png", data: "image" }]);
    expect(() => new ZipArchive(bytes)).not.toThrow();
  });

  it("rejects an archive without a valid central directory", () => {
    expect(() => new ZipArchive(new Uint8Array([1, 2, 3, 4]))).toThrow("Invalid ZIP directory");
  });

  it("rejects traversal entries before EPUB.js can read them", () => {
    expect(() => new ZipArchive(makeZip([{ name: "../escape.txt", data: "x" }]))).toThrow("Unsafe ZIP entry path");
    expect(() => new ZipArchive(makeZip([{ name: "/absolute.txt", data: "x" }]))).toThrow("Unsafe ZIP entry path");
  });
});