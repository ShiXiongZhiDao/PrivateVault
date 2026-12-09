interface ZipEntry {
  name: string;
  method: number;
  flags: number;
  compressedSize: number;
  size: number;
  localOffset: number;
}

export class ZipArchive {
  private readonly entries = new Map<string, ZipEntry>();
  private readonly view: DataView;
  readonly bytes: Uint8Array;

  constructor(bytes: Uint8Array) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let end = bytes.length - 22;
    while (end >= Math.max(0, bytes.length - 65_557) && this.view.getUint32(end, true) !== 0x06054b50) end -= 1;
    if (end < 0 || this.view.getUint32(end, true) !== 0x06054b50) throw new Error("Invalid ZIP directory");
    const count = this.view.getUint16(end + 10, true);
    const centralSize = this.view.getUint32(end + 12, true);
    const centralOffset = this.view.getUint32(end + 16, true);
    if (count > 20_000 || centralSize > 32 * 1024 * 1024 || centralOffset + centralSize > bytes.length) throw new Error("ZIP limits exceeded");
    let cursor = centralOffset;
    let totalSize = 0;
    for (let index = 0; index < count; index += 1) {
      if (cursor + 46 > bytes.length || this.view.getUint32(cursor, true) !== 0x02014b50) throw new Error("Invalid ZIP entry");
      const flags = this.view.getUint16(cursor + 8, true);
      const method = this.view.getUint16(cursor + 10, true);
      const compressedSize = this.view.getUint32(cursor + 20, true);
      const size = this.view.getUint32(cursor + 24, true);
      const nameLength = this.view.getUint16(cursor + 28, true);
      const extraLength = this.view.getUint16(cursor + 30, true);
      const commentLength = this.view.getUint16(cursor + 32, true);
      const localOffset = this.view.getUint32(cursor + 42, true);
      const nameBytes = bytes.slice(cursor + 46, cursor + 46 + nameLength);
      const name = new TextDecoder().decode(nameBytes).replace(/\\/g, "/");
      if (!name || name.startsWith("/") || name.split("/").some((part) => part === "..")) throw new Error("Unsafe ZIP entry path");
      if (flags & 1) throw new Error("Encrypted ZIP entries are not supported");
      if (method !== 0 && method !== 8) throw new Error("Unsupported ZIP compression");
      totalSize += size;
      if (totalSize > 512 * 1024 * 1024) throw new Error("Document expansion limit exceeded");
      this.entries.set(name, { name, method, flags, compressedSize, size, localOffset });
      cursor += 46 + nameLength + extraLength + commentLength;
    }
  }

  get names(): string[] {
    return [...this.entries.keys()].filter((name) => !name.endsWith("/"));
  }

  async read(name: string): Promise<Uint8Array> {
    const entry = this.entries.get(name);
    if (!entry) throw new Error(`Missing document entry: ${name}`);
    const header = entry.localOffset;
    if (header + 30 > this.bytes.length || this.view.getUint32(header, true) !== 0x04034b50) throw new Error("Invalid ZIP local header");
    const nameLength = this.view.getUint16(header + 26, true);
    const extraLength = this.view.getUint16(header + 28, true);
    const start = header + 30 + nameLength + extraLength;
    const compressed = this.bytes.slice(start, start + entry.compressedSize);
    if (entry.method === 0) return compressed;
    if (typeof DecompressionStream === "undefined") throw new Error("This WebView cannot inflate document archives");
    const stream = new Blob([compressed as BlobPart]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  }
}