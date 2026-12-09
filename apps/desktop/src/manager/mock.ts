import type {
  Asset, AssetCategory, AssetDetail, AssetPage, AssetSort,
  Folder, ListAssetsParams, ManagerTask, ManagerTaskType, ReaderTicket, RegistryEntry, SafeError, Tag, TextEncoding,
  TextPreview, VerificationReport, VaultInfo, VaultSettings, VaultStatus,
} from "./types";

import { ROOT_FOLDER_ID } from "./types";

const encoder = new TextEncoder();
let sequence = 1;

function nextId(length = 32): string {
  sequence += 1;
  return sequence.toString(16).padStart(length, "0").slice(-length);
}

function fail(category: string, code: number): never {
  throw { category, code } satisfies SafeError;
}

function bytes(...parts: Uint8Array[]): Uint8Array {
  const result = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    result.set(part, offset);
    offset += part.length;
  }
  return result;
}

function uint16(value: number): Uint8Array {
  return new Uint8Array([value & 255, (value >>> 8) & 255]);
}

function uint32(value: number): Uint8Array {
  return new Uint8Array([value & 255, (value >>> 8) & 255, (value >>> 16) & 255, (value >>> 24) & 255]);
}

const crcTable = Array.from({ length: 256 }, (_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  return value >>> 0;
});

function crc32(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of data) crc = crcTable[(crc ^ byte) & 255] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

export function makeZip(entries: Array<{ name: string; data: string | Uint8Array }>): Uint8Array {
  const localParts: Uint8Array[] = [];
  const centralParts: Uint8Array[] = [];
  let offset = 0;
  for (const entry of entries) {
    const name = encoder.encode(entry.name);
    const data = typeof entry.data === "string" ? encoder.encode(entry.data) : entry.data;
    const crc = crc32(data);
    const local = bytes(
      uint32(0x04034b50), uint16(20), uint16(0x0800), uint16(0), uint16(0), uint16(0),
      uint32(crc), uint32(data.length), uint32(data.length), uint16(name.length), uint16(0), name, data,
    );
    localParts.push(local);
    centralParts.push(bytes(
      uint32(0x02014b50), uint16(20), uint16(20), uint16(0x0800), uint16(0), uint16(0), uint16(0),
      uint32(crc), uint32(data.length), uint32(data.length), uint16(name.length), uint16(0), uint16(0),
      uint16(0), uint16(0), uint32(0), uint32(offset), name,
    ));
    offset += local.length;
  }
  const central = bytes(...centralParts);
  return bytes(...localParts, central, uint32(0x06054b50), uint16(0), uint16(0), uint16(entries.length), uint16(entries.length), uint32(central.length), uint32(offset), uint16(0));
}

function base64(data: Uint8Array): string {
  let binary = "";
  for (const byte of data) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function svgData(label: string, hue: number): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="640" viewBox="0 0 960 640"><defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="hsl(${hue} 38% 24%)"/><stop offset="1" stop-color="hsl(${(hue + 55) % 360} 46% 62%)"/></linearGradient></defs><rect width="960" height="640" fill="url(#g)"/><circle cx="710" cy="170" r="82" fill="hsl(${(hue + 30) % 360} 70% 78%)"/><path d="M0 520 260 250 430 450 610 300 960 570V640H0Z" fill="hsl(${hue} 28% 16%)" opacity=".78"/><path d="M0 575 220 420 410 560 670 400 960 545V640H0Z" fill="hsl(${hue} 30% 10%)" opacity=".72"/><text x="54" y="84" fill="white" font-family="Segoe UI,sans-serif" font-size="30">${label}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const pixelPng = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="), (char) => char.charCodeAt(0));

function wavData(): string {
  const sampleRate = 8000;
  const samples = sampleRate;
  const data = new Uint8Array(44 + samples);
  const view = new DataView(data.buffer);
  const write = (offset: number, text: string) => [...text].forEach((char, index) => view.setUint8(offset + index, char.charCodeAt(0)));
  write(0, "RIFF"); view.setUint32(4, 36 + samples, true); write(8, "WAVE"); write(12, "fmt ");
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true); view.setUint32(28, sampleRate, true); view.setUint16(32, 1, true); view.setUint16(34, 8, true);
  write(36, "data"); view.setUint32(40, samples, true);
  for (let index = 0; index < samples; index += 1) data[44 + index] = 128 + Math.round(Math.sin(index / 18) * 28);
  return `data:audio/wav;base64,${base64(data)}`;
}

function mockPdf(): string {
  const text = "Private Vault synthetic PDF";
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 7 0 R >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    `<< /Length ${text.length + 12} >>\nstream\nBT /F1 20 Tf 72 720 Td (${text}) Tj ET\nendstream`,
    "<< /Length 53 >>\nstream\nBT /F1 20 Tf 72 720 Td (Page two - local preview) Tj ET\nendstream",
  ];
  let pdf = "%PDF-1.4\n";
  const offsets = [0];
  objects.forEach((object, index) => { offsets.push(pdf.length); pdf += `${index + 1} 0 obj\n${object}\nendobj\n`; });
  const xref = pdf.length;
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  offsets.slice(1).forEach((offset) => { pdf += `${offset.toString().padStart(10, "0")} 00000 n \n`; });
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF`;
  return `data:application/pdf;base64,${base64(encoder.encode(pdf))}`;
}

function comicZip(): Uint8Array {
  return makeZip([1, 2, 3, 4].map((page) => ({ name: `pages/page-${page}.png`, data: pixelPng })));
}

function epubZip(): Uint8Array {
  return makeZip([
    { name: "mimetype", data: "application/epub+zip" },
    { name: "META-INF/container.xml", data: '<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>' },
    { name: "OEBPS/content.opf", data: '<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>The Quiet Valley</dc:title><dc:creator>Synthetic Author</dc:creator></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="chapter1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="chapter2.xhtml" media-type="application/xhtml+xml"/><item id="css" href="style.css" media-type="text/css"/><item id="img" href="pixel.png" media-type="image/png"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>' },
    { name: "OEBPS/nav.xhtml", data: '<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol><li><a href="chapter1.xhtml">Arrival</a></li><li><a href="chapter2.xhtml">Evening</a></li></ol></nav></body></html>' },
    { name: "OEBPS/chapter1.xhtml", data: '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Arrival</title><link rel="stylesheet" href="style.css"/></head><body><img src="pixel.png" alt="illustration"/><h1>Arrival</h1><p>The road descended through the pines before the lake appeared.</p><p>Everything here is synthetic preview content.</p></body></html>' },
    { name: "OEBPS/chapter2.xhtml", data: '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Evening</title></head><body><h1>Evening</h1><p>By evening the mountains had turned blue. Reading progress is stored locally in the encrypted Manifest.</p></body></html>' },
    { name: "OEBPS/pixel.png", data: pixelPng },
    { name: "OEBPS/style.css", data: "body{font-family:serif;line-height:1.8;max-width:42rem;margin:3rem auto;padding:0 1rem}h1{color:#8a611d}img{display:block;max-width:100%;margin:0 auto 1.5rem}" },
  ]);
}

const categoryFor = (asset: Asset): AssetCategory => {
  const extension = asset.name.split(".").pop()?.toLowerCase() ?? "";
  if (["jpg", "jpeg", "png", "gif", "webp", "avif", "bmp"].includes(extension)) return "image";
  if (["mp4", "webm", "mov", "avi", "mkv", "m4v", "hevc", "h265"].includes(extension)) return "video";
  if (["cbz"].includes(extension)) return "comic";
  if (["epub"].includes(extension)) return "novel";
  if (["pdf", "txt", "md", "docx", "xlsx", "pptx"].includes(extension)) return "document";
  if (["mp3", "flac", "wav", "m4a", "ogg"].includes(extension)) return "audio";
  if (["zip", "7z", "rar", "cbr"].includes(extension)) return "archive";
  return "other";
};

interface MockTaskRecord {
  taskId: string;
  type: ManagerTaskType;
  label: string;
  total: number;
  bytesTotal: number;
  createdAt: number;
  cancelled: boolean;
  verification?: VerificationReport;
}

export class MockManagerBackend {
  private status: VaultStatus = { locked: true, path: null, formatVersion: 1 };
  private info: VaultInfo = { vaultName: "Personal Vault", assetCount: 10008, folderCount: 4, tagCount: 5, totalBytes: 0, formatVersion: 1, manifestGeneration: 4 };
  private settings: VaultSettings = { autoLockMinutes: 10, defaultSort: 1, viewMode: 0 };
  private registry: RegistryEntry[] = [
    { vaultId: "11111111111111111111111111111111", name: "Personal Vault", path: "D:\\PrivateVaults\\Personal Vault.pvmvault", createdAt: Math.floor(Date.now() / 1000) - 86400, lastUsedAt: Math.floor(Date.now() / 1000) - 3600 },
  ];
  private folders: Folder[] = [];
  private tags: Tag[] = [];
  private assets: Asset[] = [];
  private tickets = new Map<string, { assetId: string; ticket: ReaderTicket }>();
  private tasks = new Map<string, MockTaskRecord>();
  private recoveryEnabled = false;
  private pendingRecovery = "";

  constructor() {
    const now = Date.now();
    this.folders = [
      { id: nextId(), parentId: ROOT_FOLDER_ID, name: "Personal", sortOrder: 0, deleted: false, deletedAt: 0, trashGroup: ROOT_FOLDER_ID },
      { id: nextId(), parentId: ROOT_FOLDER_ID, name: "Work", sortOrder: 1, deleted: false, deletedAt: 0, trashGroup: ROOT_FOLDER_ID },
      { id: nextId(), parentId: ROOT_FOLDER_ID, name: "Trips", sortOrder: 2, deleted: false, deletedAt: 0, trashGroup: ROOT_FOLDER_ID },
      { id: nextId(), parentId: this.folders[2]?.id ?? ROOT_FOLDER_ID, name: "2026", sortOrder: 0, deleted: false, deletedAt: 0, trashGroup: ROOT_FOLDER_ID },
    ];
    this.tags = ["Family", "Receipts", "Inspiration", "Travel", "Read later"].map((name) => ({ id: nextId(), name }));
    this.folders[3].parentId = this.folders[2].id;
    const definitions: Array<[string, string, AssetCategory]> = [
      ["Alpine lake.jpg", "image/jpeg", "image"], ["Field notes.txt", "text/plain", "document"],
      ["The Last Signal.cbz", "application/vnd.comic-book+zip", "comic"], ["Quiet Valley.epub", "application/epub+zip", "novel"],
      ["Project brief.pdf", "application/pdf", "document"], ["Mountain road.mp4", "video/mp4", "video"],
      ["Sunday ambient.flac", "audio/flac", "audio"], ["Archive.zip", "application/zip", "archive"],
      ["Receipt.pdf", "application/pdf", "document"], ["Portrait.webp", "image/webp", "image"],
      ["Legacy.mkv", "video/x-matroska", "video"], ["Scan.svg", "image/svg+xml", "other"],
    ];
    const nowSeconds = Math.floor(now / 1000);
    this.assets = Array.from({ length: 10008 }, (_, index) => {
      const [baseName, mime, category] = definitions[index % definitions.length];
      const extension = baseName.includes(".") ? `.${baseName.split(".").pop()}` : "";
      const name = index < 12 ? baseName : `${baseName.slice(0, -extension.length)} ${String(index + 1).padStart(4, "0")}${extension}`;
      const deleted = index >= 10001;
      const trashGroup = deleted ? nextId() : ROOT_FOLDER_ID;
      return {
        id: nextId(), name, size: 128 * 1024 + (index % 512) * 1024 * 1024, mime,
        folderId: index % 3 === 0 ? ROOT_FOLDER_ID : this.folders[index % this.folders.length]?.id ?? ROOT_FOLDER_ID,
        tagIds: index % 3 === 0 ? [this.tags[index % this.tags.length]?.id ?? ROOT_FOLDER_ID] : [],
        favorite: index % 11 === 0, importedAt: nowSeconds - index * 75, objectId: nextId(), thumbId: category === "video" ? null : nextId(),
        deleted, deletedAt: deleted ? nowSeconds - 60 : 0, trashGroup,
        progress: category === "novel" || category === "comic" || category === "document" ? JSON.stringify({ v: 1, page: index % 4 }) : "",
        progressAt: nowSeconds - 120,
      } satisfies Asset;
    });
    this.info.assetCount = this.assets.length;
    this.info.totalBytes = this.assets.reduce((sum, asset) => sum + asset.size, 0);
    this.info.folderCount = this.folders.length;
    this.info.tagCount = this.tags.length;
  }

  async call(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
    await new Promise((resolve) => setTimeout(resolve, 90));
    const str = (key: string) => String(args[key] ?? "");
    switch (command) {
      case "get_vault_status": return { ...this.status };
      case "list_vaults": return this.registry.map((entry) => ({ ...entry }));
      case "register_vault": {
        const path = str("path");
        if (this.registry.some((entry) => entry.path === path)) {
          const existing = this.registry.find((entry) => entry.path === path);
          if (existing) { existing.lastUsedAt = Math.floor(Date.now() / 1000); return { ...existing }; }
        }
        const entry: RegistryEntry = {
          vaultId: nextId(), name: path.split("\\").pop()?.replace(/\.pvmvault$/i, "") ?? path, path,
          createdAt: Math.floor(Date.now() / 1000), lastUsedAt: Math.floor(Date.now() / 1000),
        };
        this.registry.push(entry);
        return { ...entry };
      }
      case "unregister_vault": {
        this.registry = this.registry.filter((entry) => entry.path !== str("path"));
        return null;
      }
      case "delete_vault": {
        const password = args.password ? str("password") : "";
        const recovery = args.recoveryCode ? str("recoveryCode") : "";
        /* 与 open_vault 同一 mock 契约：密码仅 "mock"、恢复码仅 "mock-recovery" 通过 */
        if (password && password !== "mock") fail("wrong_password", 8003);
        if (recovery && recovery !== "mock-recovery") fail("wrong_password", 8003);
        if (!password && !recovery) fail("invalid_input", 8001);
        this.registry = this.registry.filter((entry) => entry.path !== str("path"));
        if (this.status.path === str("path")) this.status = { locked: true, path: null, formatVersion: 1 };
        return null;
      }
      case "rename_vault": {
        const name = str("newName");
        if (this.status.locked) fail("locked", 8000);
        this.info = { ...this.info, vaultName: name };
        if (this.status.path) {
          const dir = this.status.path.split("\\").slice(0, -1).join("\\");
          const oldPath = this.status.path;
          const newPath = `${dir}\\${name}.pvmvault`;
          this.registry = this.registry.map((entry) => entry.path === oldPath ? { ...entry, name, path: newPath } : entry);
          this.status = { ...this.status, path: newPath };
        }
        return { ...this.info };
      }
      case "create_vault": {
        if (!str("name").trim()) fail("invalid_input", 8001);
        const path = `${str("parentDir")}\\${str("name")}.pvmvault`;
        this.status = { locked: false, path, formatVersion: 1 };
        this.registry = this.registry.filter((entry) => entry.path !== path);
        this.registry.push({
          vaultId: nextId(), name: str("name"), path,
          createdAt: Math.floor(Date.now() / 1000), lastUsedAt: Math.floor(Date.now() / 1000),
        });
        return { ...this.info, path: this.status.path };
      }
      case "open_vault": {
        const password = args.password ? str("password") : "";
        const recovery = args.recoveryCode ? str("recoveryCode") : "";
        // 严格校验：密码仅 "mock" 成功、恢复码仅 "mock-recovery" 成功，其余凭据错误 → 拒绝路径（ADR-0026 拒绝动画）
        if (password && password !== "mock") fail("wrong_password", 8003);
        if (recovery && recovery !== "mock-recovery") fail("wrong_password", 8003);
        if (!password && !recovery) fail("invalid_input", 8001);
        if (!this.recoveryEnabled && recovery) fail("invalid_input", 8001);
        this.status = { ...this.status, locked: false, path: str("path") || "D:\\PrivateVaults\\Personal Vault.pvmvault" };
        if (args.register !== false) {
          const path = this.status.path ?? "";
          this.registry = this.registry.filter((entry) => entry.path !== path);
          this.registry.push({ vaultId: "11111111111111111111111111111111", name: this.info.vaultName, path, createdAt: Math.floor(Date.now() / 1000) - 86400, lastUsedAt: Math.floor(Date.now() / 1000) });
        }
        return { ...this.info };
      }
      case "reset_vault_password": return null;
      case "get_rate_limit_status": return 0;
      case "get_recovery_status": return this.recoveryEnabled;
      case "begin_recovery_setup": {
        if (this.status.locked) fail("locked", 8000);
        this.pendingRecovery = "0123-4567-89AB-CDEF-GHJK-MNPQ-RSTV-WXYZ-0123";
        return this.pendingRecovery;
      }
      case "commit_recovery_setup":
        if (!this.pendingRecovery) fail("invalid_input", 8001);
        this.recoveryEnabled = true;
        this.pendingRecovery = "";
        return null;
      case "cancel_recovery_setup":
        this.pendingRecovery = "";
        return null;
      case "lock_vault":
        this.tickets.clear();
        this.status = { ...this.status, locked: true };
        return null;
      case "get_vault_info":
        if (this.status.locked) fail("locked", 8000);
        return { ...this.info };
      case "get_vault_settings":
        if (this.status.locked) fail("locked", 8000);
        return { ...this.settings };
      case "update_vault_settings":
        this.settings = { ...this.settings, ...(args.settings as Partial<VaultSettings>) };
        return { ...this.settings };
      case "list_folders": return this.folders.filter((folder) => !folder.deleted).map((folder) => ({ ...folder }));
      case "create_folder": {
        const folder: Folder = { id: nextId(), parentId: str("parentId") || ROOT_FOLDER_ID, name: str("name"), sortOrder: this.folders.length, deleted: false, deletedAt: 0, trashGroup: ROOT_FOLDER_ID };
        this.folders.push(folder); this.info.folderCount = this.folders.length; return folder;
      }
      case "rename_folder": {
        const folder = this.folders.find((item) => item.id === str("folderId"));
        if (!folder) fail("not_found", 8004);
        folder.name = str("name"); return folder;
      }
      case "move_folder": {
        const folder = this.folders.find((item) => item.id === str("folderId"));
        if (!folder) fail("not_found", 8004);
        folder.parentId = str("parentId") || ROOT_FOLDER_ID; return folder;
      }
      case "delete_folder": {
        const folder = this.folders.find((item) => item.id === str("folderId"));
        if (!folder) fail("not_found", 8004);
        const group = nextId(); folder.deleted = true; folder.trashGroup = group; folder.deletedAt = Date.now();
        return group;
      }
      case "list_tags": return this.tags.map((tag) => ({ ...tag }));
      case "create_tag": {
        const tag = { id: nextId(), name: str("name") }; this.tags.push(tag); this.info.tagCount = this.tags.length; return tag;
      }
      case "rename_tag": {
        const tag = this.tags.find((item) => item.id === str("tagId"));
        if (!tag) fail("not_found", 8004);
        tag.name = str("name"); return tag;
      }
      case "delete_tag": {
        const tagIds = new Set([str("tagId")]);
        this.tags = this.tags.filter((tag) => !tagIds.has(tag.id));
        this.assets.forEach((asset) => { asset.tagIds = asset.tagIds.filter((id) => !tagIds.has(id)); });
        this.info.tagCount = this.tags.length; return null;
      }
      case "list_assets": {
        const query = args.query as {
          text?: string; query?: string; folderId?: string | null; tagIds?: string[]; favoriteOnly?: boolean;
          taggedOnly?: boolean; trash?: boolean; category?: ListAssetsParams["filter"]["category"]; recent?: boolean;
          descending?: boolean; sort?: string; offset?: number; limit?: number;
          filter?: ListAssetsParams["filter"]; sortField?: ListAssetsParams["sort"];
        };
        const filter = query.filter ?? {
          folderId: query.folderId ?? undefined,
          tagIds: query.tagIds ?? [],
          favoriteOnly: query.favoriteOnly ?? false,
          taggedOnly: query.taggedOnly ?? false,
          trash: query.trash ?? false,
          category: query.category ?? undefined,
          recent: query.recent ?? false,
        };
        const sortField = query.sort === "importedat" ? "importedAt" : (query.sort as ListAssetsParams["sort"]["field"] | undefined);
        const sort = query.sortField ?? (sortField ? { field: sortField, direction: (query.descending ? "desc" : "asc") as "desc" | "asc" } : undefined);
        return this.listAssets({
          query: query.query ?? query.text ?? "",
          filter,
          sort: sort ?? { field: "name", direction: "asc" },
          offset: query.offset ?? 0,
          limit: query.limit ?? 48,
        });
      }
      case "get_asset_detail": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        return { ...asset, originalName: asset.name } satisfies AssetDetail;
      }
      case "update_asset_metadata": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        if (typeof args.name === "string") asset.name = args.name;
        if (typeof args.favorite === "boolean") asset.favorite = args.favorite;
        return { ...asset };
      }
      case "move_assets": {
        const ids = new Set(args.assetIds as string[]);
        this.assets.forEach((asset) => { if (ids.has(asset.id)) asset.folderId = str("folderId"); });
        return null;
      }
      case "soft_delete_assets": {
        const ids = new Set(args.assetIds as string[]);
        const group = nextId();
        this.assets.forEach((asset) => { if (ids.has(asset.id)) { asset.deleted = true; asset.deletedAt = Date.now(); asset.trashGroup = group; } });
        return group;
      }
      case "restore_trash": {
        const groups = new Set(args.groups as string[]);
        this.assets.forEach((asset) => { if (groups.has(asset.trashGroup)) { asset.deleted = false; asset.deletedAt = 0; } });
        this.folders.forEach((folder) => { if (groups.has(folder.trashGroup)) { folder.deleted = false; folder.deletedAt = 0; } });
        return null;
      }
      case "purge_trash": {
        const groups = new Set(args.groups as string[]);
        this.assets = this.assets.filter((asset) => !groups.has(asset.trashGroup));
        this.folders = this.folders.filter((folder) => !groups.has(folder.trashGroup));
        this.info.assetCount = this.assets.length; this.info.folderCount = this.folders.length; return null;
      }
      case "assign_tags": {
        const ids = new Set(args.assetIds as string[]); const tags = args.tagIds as string[];
        this.assets.forEach((asset) => { if (ids.has(asset.id)) asset.tagIds = [...new Set([...asset.tagIds, ...tags])].slice(0, 64); }); return null;
      }
      case "remove_tags": {
        const ids = new Set(args.assetIds as string[]); const tags = new Set(args.tagIds as string[]);
        this.assets.forEach((asset) => { if (ids.has(asset.id)) asset.tagIds = asset.tagIds.filter((id) => !tags.has(id)); }); return null;
      }
      case "preflight_import": {
        const paths = (args.paths as string[] | undefined) ?? [];
        const seen = new Map<string, number>();
        for (const path of paths) seen.set(path, (seen.get(path) ?? 0) + 1);
        const duplicates = [...seen.entries()].filter(([, count]) => count > 1).map(([path, count]) => ({ hash: path, name: path.split(/[\\/]/).pop() ?? path, size: 0, paths: Array(count).fill(path), existingAssetIds: [] }));
        return { filesTotal: paths.length, bytesTotal: 0, duplicates };
      }
      // ADR-0036：mock 没有真实明文，用「同名不同路径」模拟「同内容不同容器名」的重复，
      // 以便端到端验证去重弹窗；不相关的多选不会被伪造成重复。
      case "preflight_import_pvlt": {
        const paths = (args.paths as string[] | undefined) ?? [];
        // 真实预检要逐个解密容器；mock 用每容器 ~600ms 模拟这段耗时，
        // 否则「正在检查重复文件」的反馈在 mock 下永远看不到。
        await new Promise((resolve) => setTimeout(resolve, paths.length * 600));
        const byName = new Map<string, string[]>();
        for (const path of paths) {
          const name = path.split(/[\\/]/).pop() ?? path;
          byName.set(name, [...(byName.get(name) ?? []), path]);
        }
        const duplicates = [...byName.entries()].filter(([, values]) => values.length > 1).map(([name, values]) => ({ hash: name, name, size: 0, paths: values, existingAssetIds: [] }));
        return { filesTotal: paths.length, bytesTotal: 0, duplicates };
      }
      case "import_files": return this.startTask("import", str("label") || "Import files", (args.paths as string[]).length);
      case "import_pvlt_batch": {
        const paths = (args.paths as string[] | undefined) ?? [];
        // 跳过重复时，同名容器只算一个（与真实引擎的明文去重结果同理）。
        const count = args.skipDuplicates ? new Set(paths.map((path) => path.split(/[\\/]/).pop() ?? path)).size : paths.length;
        return this.startTask("importPvlt", "Import PVLT", count);
      }
      case "export_assets_pvlt": return this.startTask("exportPvlt", "Export PVLT", (args.assetIds as string[]).length);
      case "export_assets_plain": return this.startTask("exportPlain", "Export plaintext", (args.assetIds as string[]).length);
      case "open_asset_reader": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        const token = nextId(64);
        const ticket = this.ticketFor(asset, token);
        this.tickets.set(token, { assetId: asset.id, ticket }); return ticket;
      }
      case "close_asset_reader": this.tickets.delete(str("token")); return null;
      case "generate_thumbnail": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        asset.thumbId = nextId(32);
        return { assetId: asset.id, thumbId: asset.thumbId, width: 320, height: 180, replaced: false };
      }
      case "generate_video_thumbnail": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        asset.thumbId = nextId(32);
        return { assetId: asset.id, thumbId: asset.thumbId, width: 640, height: 360, replaced: false };
      }
      case "store_asset_thumbnail": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        asset.thumbId = nextId(32);
        return null;
      }
      case "read_text_preview": {
        const record = this.tickets.get(str("token"));
        if (!record) fail("session_expired", 8008);
        return { text: "Chapter 1: The Road\n\nThe road descended through the pines before the lake appeared, almost without warning.\nWe parked beside the old trail marker and listened.\nWater moved against the shore with a patience that made the past week feel very far away.\n\nChapter 2: The Lake\n\nA heron crossed the water and vanished into the reeds.\nThe trail climbed above the shore, and the valley opened below us.\n\nChapter 3: Evening\n\nBy evening the mountains had turned blue.\nThis is synthetic text for the Manager mock preview. Switch encoding or paragraph flow to test the reader controls.", encoding: (str("encoding") || "utf-8") as TextEncoding, truncated: false } satisfies TextPreview;
      }
      case "save_reading_progress": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (asset) { const progress = str("progress"); if (new TextEncoder().encode(progress).length <= 4_096) { asset.progress = progress; asset.progressAt = Date.now(); } } return null;
      }
      case "get_asset_document": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        const kind = categoryFor(asset) === "comic" ? "cbz" : "epub";
        const names = kind === "cbz" ? ["001.jpg", "002.jpg", "003.jpg"] : ["OEBPS/Text/ch1.xhtml", "OEBPS/Text/ch2.xhtml"];
        const entries = names.map((name, index) => ({ name, compressedSize: 1024 + index, uncompressedSize: 4096 + index }));
        return { kind, entries, cover: kind === "cbz" ? entries[0] : null };
      }
      case "record_activity": return null;
      case "open_viewer_asset_reader": {
        const asset = this.assets.find((item) => item.id === str("assetId"));
        if (!asset) fail("not_found", 8004);
        const token = nextId(64);
        const ticket = this.ticketFor(asset, token);
        this.tickets.set(token, { assetId: asset.id, ticket }); return ticket;
      }
      case "open_viewer_window": return { label: "viewer-mock", created: true };
      case "close_viewer_window": return null;
      case "register_viewer_ticket": return null;
      case "change_vault_password": return null;
      case "verify_vault": {
        const taskId = this.startTask("verify", "Verify vault", this.assets.length);
        const task = this.tasks.get(taskId);
        if (task) task.verification = { mode: str("mode") as VerificationReport["mode"], checkedObjects: this.assets.length, checkedThumbnails: 0, issues: [] };
        return taskId;
      }
      case "create_backup": return this.startTask("backup", "Backup", 1);
      case "inspect_backup": return { header: { vaultId: "11".repeat(16), createdAt: Date.now(), entryCount: 4, totalFileBytes: 4096 }, entries: [] };
      case "verify_backup": return this.startTask("verify", "Verify backup", 1);
      case "restore_backup": return this.startTask("restore", "Restore backup", 1);
      case "get_manager_task_status": return this.taskStatus(str("taskId"));
      case "list_manager_tasks": return [...this.tasks.keys()].map((id) => this.taskStatus(id));
      case "cancel_manager_task": {
        const task = this.tasks.get(str("taskId")); if (task) task.cancelled = true; return Boolean(task);
      }
      case "plugin:dialog|open":
        return args.multiple ? ["D:\\Demo\\first.jpg", "D:\\Demo\\second.jpg"] : args.directory ? "D:\\PrivateVaults" : "D:\\Demo\\sample.jpg";
      default: fail("unsupported", 8005);
    }
  }

  private listAssets(params: ListAssetsParams): AssetPage {
    const query = params.query.trim().toLocaleLowerCase();
    const filter = params.filter ?? {};
    let assets = this.assets.filter((asset) => {
      if (Boolean(filter.trash) !== asset.deleted) return false;
      if (query && !asset.name.toLocaleLowerCase().includes(query)) return false;
      if (filter.folderId && asset.folderId !== filter.folderId) return false;
      if (filter.tagIds?.length && !filter.tagIds.some((id) => asset.tagIds.includes(id))) return false;
      if (filter.favoriteOnly && !asset.favorite) return false;
      if (filter.taggedOnly && !asset.tagIds.length) return false;
      if (filter.recent && Date.now() / 1000 - asset.importedAt > 7 * 86400) return false;
      if (filter.category && categoryFor(asset) !== filter.category) return false;
      return true;
    });
    const sort: AssetSort = params.sort ?? { field: "name", direction: "asc" };
    assets = [...assets].sort((left, right) => {
      const factor = sort.field === "size" ? left.size - right.size : sort.field === "importedAt" ? left.importedAt - right.importedAt : sort.field === "type" ? left.mime.localeCompare(right.mime) : left.name.localeCompare(right.name, undefined, { numeric: true });
      return sort.direction === "desc" ? -factor : factor;
    });
    const offset = params.offset ?? 0;
    const limit = params.limit ?? 48;
    return { assets: assets.slice(offset, offset + limit).map((asset) => ({ ...asset, tagIds: [...asset.tagIds] })), total: assets.length, snapshotGeneration: this.info.manifestGeneration };
  }

  private ticketFor(asset: Asset, token: string): ReaderTicket {
    const extension = asset.name.split(".").pop()?.toLowerCase();
    const category = categoryFor(asset);
    let streamUrl = "";
    if (category === "image") streamUrl = svgData(asset.name, Number.parseInt(asset.id.slice(0, 4), 16) % 360);
    else if (category === "comic") streamUrl = `data:application/zip;base64,${base64(comicZip())}`;
    else if (category === "novel") streamUrl = `data:application/epub+zip;base64,${base64(epubZip())}`;
    else if (extension === "cbz") streamUrl = `data:application/zip;base64,${base64(comicZip())}`;
    else if (extension === "pdf") streamUrl = mockPdf();
    else if (category === "audio") streamUrl = wavData();
    else if (extension === "txt" || extension === "md") streamUrl = `data:text/plain;charset=utf-8,${encodeURIComponent("Synthetic text preview")}`;
    else streamUrl = `data:${asset.mime};base64,`;
    const thumbUrl = asset.thumbId || category === "image" ? (category === "image" ? streamUrl : svgData(asset.name, Number.parseInt(asset.id.slice(0, 4), 16) % 360)) : null;
    return { token, streamUrl, thumbUrl, mime: asset.mime, size: asset.size, hasThumbnail: Boolean(thumbUrl), progress: asset.progress ?? "" };
  }

  private startTask(type: ManagerTaskType, label: string, total: number): string {
    const taskId = nextId();
    this.tasks.set(taskId, { taskId, type, label, total: Math.max(1, total), bytesTotal: Math.max(1, total) * 4 * 1024 * 1024, createdAt: Date.now(), cancelled: false });
    return taskId;
  }

  private taskStatus(taskId: string): ManagerTask | null {
    const task = this.tasks.get(taskId);
    if (!task) return null;
    const ratio = task.cancelled ? 0.35 : Math.min(1, (Date.now() - task.createdAt) / 4500);
    const filesDone = Math.floor(task.total * ratio);
    const bytesDone = Math.floor(task.bytesTotal * ratio);
    return {
      taskId, type: task.type, label: task.label,
      state: task.cancelled ? "cancelled" : ratio >= 1 ? "completed" : "running",
      progress: { filesTotal: task.total, filesDone, bytesTotal: task.bytesTotal, bytesDone, currentFile: ratio < 1 ? `synthetic-${filesDone + 1}.bin` : null, bytesPerSecond: task.bytesTotal / 4.5, etaSeconds: Math.max(0, Math.ceil(4.5 * (1 - ratio))) },
      verification: task.verification,
      createdAt: task.createdAt,
    };
  }
}
