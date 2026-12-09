#!/usr/bin/env node
import { createHash } from "node:crypto";
import {
  copyFileSync,
  createReadStream,
  createWriteStream,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const LOCK = JSON.parse(readFileSync(join(ROOT, "crates/vault-video-player/engine.lock.json"), "utf8"));
const DEFAULT_CACHE = join(ROOT, "apps/desktop/src-tauri/resources/engine");
const PACKAGE_CACHE = join(ROOT, "apps/desktop/src-tauri/.cache/video-engine");
const REPO_LICENSES = join(ROOT, "crates/vault-video-player/licenses");

function arg(name) {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : undefined;
}

function sha256File(path) {
  return new Promise((resolveHash, reject) => {
    const hash = createHash("sha256");
    createReadStream(path)
      .on("data", (chunk) => hash.update(chunk))
      .on("error", reject)
      .on("end", () => resolveHash(hash.digest("hex")));
  });
}

async function verify(path, size, digest, label) {
  if (!existsSync(path)) throw new Error(`${label} missing: ${path}`);
  if (statSync(path).size !== size) {
    throw new Error(`${label} size mismatch: ${statSync(path).size} != ${size}`);
  }
  const actual = await sha256File(path);
  if (actual !== digest) throw new Error(`${label} SHA-256 mismatch: ${actual} != ${digest}`);
}

async function download(url, destination, expectedSize) {
  console.log(`downloading ${url}`);
  const response = await fetch(url, { redirect: "follow", signal: AbortSignal.timeout(300_000) });
  if (!response.ok || !response.body) throw new Error(`download failed: HTTP ${response.status}`);
  let received = 0;
  const limiter = new Transform({
    transform(chunk, _encoding, callback) {
      received += chunk.length;
      if (received > expectedSize) {
        callback(new Error(`download exceeded pinned size ${expectedSize}`));
      } else {
        callback(null, chunk);
      }
    },
  });
  await pipeline(Readable.fromWeb(response.body), limiter, createWriteStream(destination));
}

function extractZip(zipPath, destination) {
  const localZip = join(destination, "engine.zip");
  copyFileSync(zipPath, localZip);
  const tar = spawnSync("tar", ["-xf", "engine.zip"], { cwd: destination, encoding: "utf8" });
  if (tar.status === 0) return;
  const unzip = spawnSync("unzip", ["-o", "engine.zip"], { cwd: destination, encoding: "utf8" });
  if (unzip.status !== 0) {
    throw new Error(`package extraction failed\n${tar.stderr}\n${unzip.stderr}`);
  }
}

function extract7z(archive, destination) {
  const attempts = [
    { command: "7z", args: ["x", "-y", `-o${destination}`, archive] },
    { command: "C:/Program Files/7-Zip/7z.exe", args: ["x", "-y", `-o${destination}`, archive] },
    { command: "C:/Program Files/WinRAR/WinRAR.exe", args: ["x", "-ibck", "-y", archive, `${destination}/`] },
  ];
  const errors = [];
  for (const attempt of attempts) {
    if (attempt.command.includes("/") && !existsSync(attempt.command)) continue;
    const result = spawnSync(attempt.command, attempt.args, { encoding: "utf8", windowsHide: true });
    if (result.status === 0) return;
    errors.push(`${attempt.command}: ${result.stderr || result.error || result.status}`);
  }
  throw new Error(`7z extraction failed\n${errors.join("\n")}`);
}

function findFile(directory, name) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      const found = findFile(path, name);
      if (found) return found;
    } else if (entry.isFile() && entry.name === name) {
      return path;
    }
  }
  return null;
}

function stageLicenses(cacheDir) {
  // 幂等：目标与源目录内容一致时不复制，避免每次构建刷新 mtime 触发 tauri 重编译；
  // 源中已删除的文件同步从目标删除，保持目录一致
  const files = readdirSync(REPO_LICENSES, { withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => entry.name);
  const targetDir = join(cacheDir, "licenses");
  if (existsSync(targetDir)) {
    for (const entry of readdirSync(targetDir, { withFileTypes: true })) {
      if (entry.isFile() && !files.includes(entry.name)) {
        rmSync(join(targetDir, entry.name), { force: true });
      }
    }
  }
  const changed = files.some((name) => {
    try {
      return readFileSync(join(targetDir, name), "utf8") !== readFileSync(join(REPO_LICENSES, name), "utf8");
    } catch {
      return true;
    }
  });
  if (changed) cpSync(REPO_LICENSES, targetDir, { recursive: true });
}

function writeIfChanged(path, content) {
  try {
    if (readFileSync(path, "utf8") === content) return;
  } catch { /* missing or unreadable: write */ }
  writeFileSync(path, content);
}

function writeMetadata(cacheDir) {
  writeIfChanged(join(cacheDir, "engine.json"), JSON.stringify({
    version: LOCK.version,
    packageSha256: LOCK.package_sha256,
    upstreamSha256: LOCK.upstream_sha256,
    entrySha256: LOCK.entry_sha256,
    libmpv: LOCK.libmpv_version,
    ffmpeg: LOCK.ffmpeg_version,
    buildId: LOCK.build_id,
    sourceUrl: LOCK.source_url,
  }, null, 2) + "\n");
  writeIfChanged(join(cacheDir, "SOURCE.txt"), [
    "Private Vault bundled video engine",
    `libmpv: ${LOCK.libmpv_version}`,
    `FFmpeg: ${LOCK.ffmpeg_version}`,
    `Build: ${LOCK.build_id}`,
    `Binary upstream: ${LOCK.source_url}`,
    `mpv source: ${LOCK.mpv_source_url}`,
    `FFmpeg source: ${LOCK.ffmpeg_source_url}`,
    `Build scripts: ${LOCK.build_source_url}`,
    "The bundled libmpv/FFmpeg binaries are distributed under the licenses in licenses/.",
    "Private Vault source: see the corresponding Private-Vault source archive distributed with this release.",
    "",
  ].join("\n"));
  writeIfChanged(join(cacheDir, "HEVC_NOTICE.txt"), [
    "HEVC/H.265 notice",
    "HEVC decoding may be subject to patent rights in your jurisdiction.",
    "Private Vault does not grant any patent license for HEVC.",
    "Users are responsible for determining whether their use requires a separate license.",
    "",
  ].join("\n"));
}

function cacheComplete(cacheDir) {
  return [
    join(cacheDir, "libmpv-2.dll"),
    join(cacheDir, "licenses/COPYING.GPL-3.0"),
    join(cacheDir, "licenses/LICENSE.mpv"),
    join(cacheDir, "licenses/LICENSE.ffmpeg"),
    join(cacheDir, "engine.json"),
    join(cacheDir, "SOURCE.txt"),
    join(cacheDir, "HEVC_NOTICE.txt"),
  ].every(existsSync);
}

async function main() {
  const cacheDir = resolve(arg("--cache-dir") || DEFAULT_CACHE);
  const dll = join(cacheDir, "libmpv-2.dll");
  if (cacheComplete(cacheDir)) {
    try {
      await verify(dll, LOCK.entry_size, LOCK.entry_sha256, "libmpv");
      stageLicenses(cacheDir);
      writeMetadata(cacheDir);
      console.log(dll);
      return;
    } catch (error) {
      console.warn(String(error));
      rmSync(dll, { force: true });
    }
  }

  const from = arg("--from") || process.env.PV_ENGINE_PACKAGE;
  const temp = join(PACKAGE_CACHE, `extract-${process.pid}-${Date.now()}`);
  mkdirSync(temp, { recursive: true });
  try {
    let entry;
    if (from) {
      const packagePath = resolve(from);
      await verify(packagePath, LOCK.package_size, LOCK.package_sha256, "component package");
      extractZip(packagePath, temp);
      entry = join(temp, LOCK.entry);
    } else {
      const upstream = join(PACKAGE_CACHE, "upstream.7z");
      mkdirSync(PACKAGE_CACHE, { recursive: true });
      if (!existsSync(upstream)) await download(LOCK.source_url, upstream, LOCK.upstream_size);
      await verify(upstream, LOCK.upstream_size, LOCK.upstream_sha256, "upstream mpv archive");
      extract7z(upstream, temp);
      entry = findFile(temp, "libmpv-2.dll");
      if (!entry) throw new Error("libmpv-2.dll missing from upstream archive");
    }
    await verify(entry, LOCK.entry_size, LOCK.entry_sha256, "component entry");
    mkdirSync(cacheDir, { recursive: true });
    copyFileSync(entry, dll);
    stageLicenses(cacheDir);
    writeMetadata(cacheDir);
    console.log(dll);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error.stack || String(error));
  process.exit(1);
});
