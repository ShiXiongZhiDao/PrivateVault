# Private Vault 2.0.0 User Guide

Private Vault 2.0.0 includes the original **single-file tool** and the new **Manager vault** in one application. This guide covers Manager; the Phase 1 `.pvault` workflow remains unchanged.

## 1. Install and launch

1. Run `Private Vault_2.0.0_x64-setup.exe` and install for the current user.
2. Make sure Microsoft Edge WebView2 Runtime (x64) is installed.
3. Launch Private Vault and choose **Vault Manager** in the sidebar.
4. Vault operations work without an account or network. Installing WebView2 itself may require internet access.

> The installer and executable are not Authenticode-signed. Windows SmartScreen or antivirus software may warn. Verify the published SHA-256 values; a checksum is not a digital signature.

## 2. Create a vault

1. Choose **Create vault** on Welcome.
2. Select a local NTFS directory. Do not use OneDrive, network drives, junctions, or symbolic links.
3. Enter a vault name and master password, then confirm the password.
4. Acknowledge that a lost password cannot be recovered.

The folder name remains visible. File names, folders, tags, favorites, progress, and content are encrypted. There is no server reset, recovery key, or master backdoor.

## 3. Open and switch vaults

1. Choose **Open vault** and select a `.pvmvault` folder.
2. Enter the master password.
3. Only one vault can be active. Switching vaults locks the current one first.
4. After locking, the path may remain visible, but names, counts, assets, reader URLs, and caches are cleared from the UI.

## 4. Import assets

1. Click **Import** on Home.
2. Select files, folders, or a PVLT container.
3. Folder imports preserve relative directories. Symbolic links, junctions, and system junk such as `desktop.ini` and `Thumbs.db` are skipped and reported.
4. Progress includes file count, bytes, speed, and the current file. Import can be cancelled.
5. Source files are never modified, moved, or deleted.

PVLT imports retain the Phase 1 V1 format and KDF policy and remain decryptable by the Phase 1 tool.

## 5. Browse, search, and organize

- **Grid/List:** switch in the toolbar; large collections use paging and windowed rendering.
- **Search:** covers names, tags, folders, type, import time, and size. It does not index file contents.
- **Folders:** create, rename, move, or delete. Deleting a folder moves the whole subtree to Trash.
- **Tags:** create, rename, delete, or assign in batches. Deleting a tag does not delete assets.
- **Favorites:** toggle from details or batch actions.
- **Trash:** restore whole groups or permanently purge after confirmation.
- **Recently added:** sorted by import time. There is no recent-access list.

## 6. Preview and read

| Type | Support |
|---|---|
| JPEG/PNG/WebP/GIF/BMP | Streamed image preview, zoom, pan, previous/next |
| TXT | UTF-8, UTF-16 BOM, and GB18030 detection; manual encoding switch; 8 MiB preview limit |
| CBZ | Page list, natural sort, LTR/RTL, next-page prefetch |
| EPUB | Table of contents, chapters, safe HTML/CSS, local images and fonts |
| PDF | Bundled offline PDF.js, page numbers, zoom, rotation, fit width |
| MP4/H.264, WebM/VP9 | Video playback and seeking |
| MP3/AAC/FLAC/WAV/OGG | Audio playback and resume |

**Unsupported:** Office, CBR/RAR, MKV/HEVC, and SVG. The app explains the limitation and offers PVLT or plaintext export. It never silently launches an external player.

TXT/EPUB position, CBZ/PDF page, and media time are encrypted. Progress is merged every 30 seconds or before closing/locking.

## 7. Export

- **Export PVLT:** creates a Phase 1-compatible `.pvault` container with a separate export password.
- **Export plaintext:** removes vault protection and requires confirmation. Existing files are never overwritten.
- Batch exports run item by item; conflicts and failures are skipped and reported.

## 8. Lock and auto-lock

- Auto-lock defaults to 10 minutes, with 5/10/30 minute or Never options.
- Input, scrolling, and media playback count as activity.
- Windows lock or resume from sleep locks the vault. Minimizing does not lock immediately.
- Locking invalidates media URLs immediately. In-flight reads fail with session expired.
- Locking during a long task requests cancellation at a safe point and never interrupts an active Manifest commit.

## 9. Back up

1. Lock the vault first.
2. Open **Settings → Maintenance → Backup**.
3. Choose a destination and click **Lock and back up**.
4. A `.pvbackup` full encrypted snapshot is created.
5. The backup has no separate password, but restoring it requires the vault password.
6. Backup destinations may be exFAT or network drives; restore targets must be local NTFS.

Backups contain the highest Header/Manifest generations, objects, and thumbnails. They exclude `.lock`, older generations, and `.tmp`.

## 10. Restore

1. Keep the vault locked.
2. Open **Settings → Maintenance → Restore backup** and select a `.pvbackup`.
3. Enter the vault password, destination directory, and new vault name.
4. Keep **Verify all file hashes before restoring** enabled.
5. Restore authenticates everything in a random temporary directory before atomic publication. The target must not exist.

## 11. Forgotten password

**It cannot be recovered.** There is no server copy, reset link, recovery key, or backdoor.

- If you have a backup, restore it with the original password.
- If both password and backup are lost, the data cannot be decrypted.
- Store the password separately from backups and test recovery before deleting originals.

## 12. Troubleshooting

- **Path not allowed:** vault and restore targets must be local NTFS, not redirected, network, or reparse paths.
- **Unsupported format:** convert to a supported format. Renaming an extension does not convert the content.
- **Media session expired:** the vault may be locked. Unlock and reopen the asset.
- **PDF will not open:** use x64 WebView2 and an unencrypted PDF. Do not disable CSP.
- **Missing thumbnail:** the original asset remains available. Retry thumbnail generation from details.
- **SmartScreen warning:** verify the checksum and source. Do not disable system protection.

## 13. Security boundaries

- No account, server, telemetry, cloud API, synchronization, or automatic update.
- No app-managed plaintext preview temp files by default.
- The OS, WebView, decoders, swap, crash dumps, and clipboard are outside an absolute zero-plaintext guarantee.
- Ordinary deletion is not secure erasure.
- Checksums detect accidental corruption; they do not authenticate the publisher.
- Physical two-device recovery, Windows 11 hardware, independent audit, and exhaustive power-loss/antivirus matrices remain untested.
