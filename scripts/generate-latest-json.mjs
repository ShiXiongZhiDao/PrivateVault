// 生成 Tauri updater 的 latest.json（ADR-0040）。
//
// 用法：
//   node scripts/generate-latest-json.mjs \
//     --tag v2.1.0 \
//     --sig "release/Private.Vault_2.1.0_x64-setup.exe.sig" \
//     --notes RELEASE_NOTES.md \
//     --repo ShiXiongZhiDao/PrivateVault \
//     --asset "Private.Vault_2.1.0_x64-setup.exe" \
//     --output release/latest.json
//
// 约定：
// - tag 必须是 v*.*.*，写入清单的 version 不带 v。
// - notes 只取 RELEASE_NOTES.md 的「本版要点 / Highlights」区块；缺失时留空，
//   完整发布说明仍在 Release 页。
// - 安装包文件名不能含空白：GitHub 会把 Release 资产名里的空格改写成点，
//   清单里的 URL 就会和真实资产对不上（更新 404）。URL 仍然做百分号编码，
//   以兼容其它需要转义的字符。
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const HIGHLIGHT_HEADING = /^##\s+(?:本版要点|Highlights)\s*$/im;

export function extractHighlights(text) {
  const match = HIGHLIGHT_HEADING.exec(text);
  if (!match) return '';
  const rest = text.slice(match.index + match[0].length);
  const next = /^##\s+/m.exec(rest);
  return (next ? rest.slice(0, next.index) : rest).trim();
}

export function buildAssetUrl(repo, tag, asset) {
  return `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(asset)}`;
}

export function buildManifest({ tag, repo, asset, signature, notesText, pubDate }) {
  if (!/^v[0-9]+\.[0-9]+\.[0-9]+$/.test(tag ?? '')) {
    throw new Error(`tag 必须是 v*.*.* 三段式，收到：${tag || '<空>'}`);
  }
  if (!/^[^/\s]+\/[^/\s]+$/.test(repo ?? '')) {
    throw new Error(`--repo 必须是 owner/repo，收到：${repo || '<空>'}`);
  }
  if (!asset || !asset.endsWith('-setup.exe')) {
    throw new Error(`--asset 必须是 NSIS 安装包文件名，收到：${asset || '<空>'}`);
  }
  if (/\s/.test(asset)) {
    throw new Error(
      `--asset 不能含空白（GitHub 会把资产名里的空格改写成点，更新 URL 会 404）：${asset}`,
    );
  }
  const key = signature?.trim();
  if (!key) throw new Error('签名文件为空：检查 TAURI_SIGNING_PRIVATE_KEY 是否配好');

  return {
    version: tag.slice(1),
    notes: extractHighlights(notesText ?? ''),
    pub_date: pubDate,
    platforms: {
      'windows-x86_64': {
        signature: key,
        url: buildAssetUrl(repo, tag, asset),
      },
    },
  };
}

function argValue(name) {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : undefined;
}

function main() {
  const tag = argValue('--tag');
  const sigPath = argValue('--sig');
  const notesPath = argValue('--notes');
  const repo = argValue('--repo');
  const asset = argValue('--asset');
  const output = argValue('--output');
  const pubDate = argValue('--pub-date') ?? new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');

  for (const [name, value] of [
    ['--tag', tag],
    ['--sig', sigPath],
    ['--notes', notesPath],
    ['--repo', repo],
    ['--asset', asset],
    ['--output', output],
  ]) {
    if (!value) throw new Error(`缺少参数 ${name}`);
  }

  const manifest = buildManifest({
    tag,
    repo,
    asset,
    signature: readFileSync(sigPath, 'utf8'),
    notesText: readFileSync(notesPath, 'utf8'),
    pubDate,
  });

  if (!manifest.notes) {
    console.warn('警告：RELEASE_NOTES.md 没有「本版要点 / Highlights」区块，latest.json 的 notes 为空。');
  }

  writeFileSync(output, `${JSON.stringify(manifest, null, 2)}\n`);
  console.log('已生成 latest.json：');
  console.log(`  version: ${manifest.version}`);
  console.log(`  url: ${manifest.platforms['windows-x86_64'].url}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(`错误：${error instanceof Error ? error.message : String(error)}`);
    process.exit(1);
  }
}
