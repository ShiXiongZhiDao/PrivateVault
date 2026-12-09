import type { ReaderTicket } from "../types";
import { managerApi } from "../api";
import { documentResourceUrl } from "./assets";
import { ZipArchive } from "./zip";

const encoder = new TextEncoder();

async function fetchBytes(url: string): Promise<Uint8Array> {
  if (url.startsWith("data:")) {
    const comma = url.indexOf(",");
    const metadata = url.slice(5, comma);
    const payload = url.slice(comma + 1);
    if (metadata.includes(";base64")) return Uint8Array.from(atob(payload), (char) => char.charCodeAt(0));
    return encoder.encode(decodeURIComponent(payload));
  }
  const response = await fetch(url, { credentials: "omit", cache: "no-store" });
  if (!response.ok) throw new Error(`Document request failed (${response.status})`);
  return new Uint8Array(await response.arrayBuffer());
}

export interface DocumentModel {
  pages: string[];
  resolveUrl: (path: string, basePath?: string) => string | Promise<string>;
  dispose: () => void;
}

function safePath(path: string): string {
  const normalized = path.replace(/\\/g, "/").replace(/^\/+/, "");
  const parts = normalized.split("/").filter(Boolean);
  if (parts.some((part: string) => part === "." || part === "..") || /^[a-z]+:/i.test(normalized)) throw new Error("Unsafe document resource path");
  return parts.join("/");
}

function dirname(path: string): string {
  return path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
}

function resolvePath(path: string, basePath = ""): string {
  if (/^(?:https?|data|blob|javascript):/i.test(path) || path.startsWith("//")) throw new Error("External document resources are blocked");
  const clean = safePath(path.split(/[?#]/, 1)[0] ?? path);
  return safePath(`${dirname(basePath)}/${clean}`);
}

async function loadRemoteDocument(ticket: ReaderTicket): Promise<DocumentModel> {
  const assetId = /\/asset\/([a-f0-9]{32})\//i.exec(ticket.streamUrl)?.[1];
  if (!assetId) throw new Error("Missing document asset binding");
  const info = await managerApi.getAssetDocument(assetId);
  const pages = info.entries.map((entry) => entry.name);
  if (!pages.length) throw new Error("No readable pages in this CBZ");
  return {
    pages,
    resolveUrl: (path, basePath = "") => documentResourceUrl(ticket.streamUrl, resolvePath(path, basePath)),
    dispose: () => undefined,
  };
}

export async function loadDocument(ticket: ReaderTicket): Promise<DocumentModel> {
  if (!ticket.streamUrl.startsWith("data:")) return loadRemoteDocument(ticket);
  const archive = new ZipArchive(await fetchBytes(ticket.streamUrl));
  const objectUrls: string[] = [];
  const materialize = async (path: string) => {
    const normalized = resolvePath(path);
    const blob = new Blob([await archive.read(normalized) as BlobPart]);
    const url = URL.createObjectURL(blob);
    objectUrls.push(url);
    return url;
  };
  const dispose = () => objectUrls.forEach((url) => URL.revokeObjectURL(url));

  const pages = archive.names.filter((name) => /\.(?:png|jpe?g|gif|webp|avif|bmp)$/i.test(name)).sort((left, right) => left.localeCompare(right, undefined, { numeric: true }));
  if (!pages.length) throw new Error("No readable pages in this CBZ");
  return { pages, resolveUrl: materialize, dispose };
}
