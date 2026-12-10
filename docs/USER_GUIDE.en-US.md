# Private Vault 2.1.4 User Guide

Private Vault 2.1.4 puts the original **single-file tool** and the **Manager vault** in one application. This guide covers both; the `.pvault` container format and its Phase 1 workflow are unchanged.

## 1. Install and launch

1. Run `PrivateVault_2.1.4_x64-setup.exe` and install for the current user. The installer offers English and Simplified Chinese.
2. Microsoft Edge WebView2 Runtime (x64) is required. Windows 11 includes it; if it is missing, the installer downloads the bootstrapper, so a first install may need internet.
3. Launch Private Vault. The startup page is **Vault** by default; **Settings → Startup page** can switch it to **Encrypt / Decrypt**.
4. Vault and container operations work without an account or network. The only network requests are the update check and the About page QR images, which load from a public image host.

> The installer and executable are not Authenticode-signed. Windows SmartScreen or antivirus software may warn. Verify the published SHA-256 values; a checksum is not a digital signature.

## 2. Single-file containers (`.pvault`)

### Encrypt a file

1. Open **Encrypt**.
2. Choose one or more plain files, an output folder, and a filename mode: keep the original name or use a random name.
3. Set and confirm a password, or generate a random one. Copy a generated password before continuing.
4. Start encryption. The source file is never modified, moved or deleted, and an existing output is never overwritten.

Batch mode applies one password and one output folder to the whole selection. Files that are already `.pvault` containers are skipped, duplicates are ignored, and each file is published atomically. The application accepts plaintext files up to 16 TiB.

Passwords are normalized to Unicode NFC. Spaces and letter case are significant and are never trimmed.

### Decrypt a container

1. Open **Decrypt** and choose one or more `.pvault` containers.
2. Optionally run **Inspect structure**. It needs no password and proves structure only, not authenticity.
3. Enter the password and run the preflight. It verifies the password and the file information and shows the restore filename and original size.
4. Choose a restore folder, keep or edit the restore filename, and start decryption. Batch decryption uses each container's own original filename, and an existing target is never replaced.

Containers that use above-default Argon2id parameters ask for explicit confirmation before the password is processed.

### Verify a container

- **Structure check** — no password; checks format, version and lengths. It does not prove content authenticity.
- **Full authentication** — requires the password; authenticates every chunk and writes no plaintext.

If a previous run was interrupted, the app offers to clean up the leftover temporary files it can identify.

## 3. Create a vault

1. Choose **New vault**.
2. Select an existing local NTFS directory. Do not use OneDrive, network drives, junctions, or symbolic links.
3. Enter a vault name and master password, then confirm the password.
4. Generate a recovery code if you want a spare key, or acknowledge that a lost password cannot be recovered.

The vault folder name remains visible. File names, folders, tags, favorites, progress and content are encrypted. There is no server reset and no master backdoor.

**Recovery code** — a long-lived spare credential, shown once and valid until you regenerate it. Store it offline: Windows clipboard history, cloud clipboard and clipboard managers may keep a copy. Using it to unlock the vault requires setting a new password before the vault opens. Regenerating it in **Settings → Security** immediately invalidates the old code.

## 4. Open and switch vaults

1. The **Your vaults** list shows every registered vault. Choose one and enter its master password.
2. Only one vault can be unlocked at a time. Switching vaults locks the current one first.
3. **Open existing vault** registers a `.pvmvault` folder on this device. **Remove from list** only drops the entry; it does not delete the folder.
4. **Rename vault** updates the folder name, display name and encrypted metadata together. **Delete vault** erases the directory and requires the password or recovery code.
5. After locking, the path may remain visible, but names, counts, assets, reader URLs and caches are cleared from the UI.

If you enter a wrong password, the unlock screen reports it. After 5 failed attempts the account waits 30 seconds, after 10 it waits 5 minutes, and after 15 it waits 1 hour; a successful unlock clears the counter.

## 5. Import assets

1. Click **Import** on Home.
2. Select files, folders, or a PVLT container.
3. Folder imports preserve relative directories. Symbolic links, junctions, and system junk such as `desktop.ini` and `Thumbs.db` are skipped and reported.
4. Duplicate content is skipped after a SHA-256 pre-check. Progress includes file count, bytes, speed and the current file, and a batch runs as one visible task that can be cancelled.
5. Source files are never modified, moved, or deleted.

PVLT imports retain the Phase 1 V1 format and KDF policy and remain decryptable by the Phase 1 tool.

## 6. Browse, search and organize

- **Grid/List:** switch in the toolbar; large collections use paging and windowed rendering.
- **Search:** matches asset names, file type, folder names and tag names. Type, folder, tag and favorite filters narrow the list, and you can sort by name, import time, size or type. File contents are not indexed.
- **Folders:** create, rename, move, or delete. Deleting a folder moves the whole subtree to Trash.
- **Tags:** create, rename, delete, or assign in batches. Deleting a tag does not delete assets.
- **Favorites:** toggle from details or batch actions.
- **Trash:** restore whole groups or permanently purge after confirmation.
- **Recently added:** sorted by import time. There is no recent-access list.

## 7. Preview and read

| Type | Support |
|---|---|
| JPEG/PNG/WebP/GIF/BMP | Streamed image preview, zoom, pan, previous/next |
| TXT/Markdown/CSV/LOG | UTF-8, UTF-16 BOM, and GB18030 detection; manual encoding switch; 8 MiB preview limit; Markdown is shown as plain text |
| CBZ | Page list, natural sort, LTR/RTL, next-page prefetch |
| EPUB | Table of contents, chapters, safe HTML/CSS, local images and fonts |
| PDF | Bundled offline PDF.js, page numbers, zoom, rotation, fit width |
| MP4/MOV/MKV with H.264/HEVC, AAC/AC3 | Separate native player window with seeking, 0.5×–2.0× speed, captions and fullscreen; AVI/WMV are best effort |
| MP3/AAC/FLAC/WAV/OGG/M4A | Audio playback and resume |

The native player renders video in its own window: plaintext never enters the browser engine, no temporary plaintext file is written, and the window is excluded from screen capture by default.

**Unsupported:** Office, CBR/RAR, SVG, RMVB and DRM-protected content. The app explains the limitation and offers PVLT or plaintext export. It never silently launches an external player.

TXT/EPUB position, CBZ/PDF page, and media time are encrypted. Progress is merged every 30 seconds or before closing/locking.

## 8. Export

- **Export PVLT:** creates a Phase 1-compatible `.pvault` container with a separate export password.
- **Export plaintext:** removes vault protection and requires confirmation. Existing files are never overwritten.
- Batch exports run item by item; conflicts and failures are skipped and reported.

## 9. Lock and auto-lock

- Auto-lock defaults to 10 minutes, with 5/10/30 minute or Never options.
- Input, scrolling, and media playback count as activity.
- Windows lock or resume from sleep locks the vault. Minimizing does not lock immediately.
- Locking invalidates media URLs immediately. In-flight reads fail with session expired.
- Locking during a long task requests cancellation at a safe point and never interrupts an active Manifest commit.
- Closing the window leaves the app in the system tray; **Exit** in the tray menu locks and quits.

## 10. Back up

1. Lock the vault first.
2. Open **Settings → Maintenance → Backup**.
3. Choose a destination and click **Lock and back up**.
4. A `.pvbackup` full encrypted snapshot is created.
5. The backup has no separate password, but restoring it requires the vault password or recovery code.
6. Backup destinations may be exFAT or network drives; restore targets must be local NTFS.

Backups contain the highest Header/Manifest generations, objects, and thumbnails. They exclude `.lock`, older generations, and `.tmp`.

## 11. Restore

1. Keep the vault locked.
2. Open **Settings → Maintenance → Restore backup** and select a `.pvbackup`.
3. Enter the vault password or recovery code, destination directory, and new vault name.
4. Keep **Verify all file hashes before restoring** enabled.
5. Restore authenticates everything in a random temporary directory before atomic publication. The target must not exist.

## 12. Forgotten password

**A password alone cannot be recovered.** There is no server copy, reset link, or backdoor.

- If a recovery code was configured, choose **Use recovery code** on the unlock screen. You must set a new password before the vault opens.
- If you have a backup, restore it with the original password or recovery code.
- If password, recovery code and backup are all lost, the data cannot be decrypted.
- Store the password separately from backups and test recovery before deleting originals.

## 13. Updates

- Installed builds check for updates once after startup; **Settings → Automatically check for updates** turns this off, and **About → Check for updates** runs it manually.
- The check requests only the version manifest. No identity, filenames or vault data are uploaded.
- Installing downloads the new package, verifies its minisign signature, locks any unlocked vault, refuses while a task is running, and restarts the app.
- Portable builds can check too, but cannot install in place; they open the download page so you can replace the package manually.

## 14. Troubleshooting

- **Path not allowed:** vault and restore targets must be local NTFS, not redirected, network, or reparse paths.
- **Unsupported format:** convert to a supported format. Renaming an extension does not convert the content.
- **Media session expired:** the vault may be locked. Unlock and reopen the asset.
- **PDF will not open:** use x64 WebView2 and an unencrypted PDF. Do not disable CSP.
- **Missing thumbnail:** the original asset remains available. Retry thumbnail generation from details.
- **SmartScreen warning:** verify the checksum and source. Do not disable system protection.
- **Too many attempts:** wait for the cooldown shown on the unlock screen, then enter the correct password or recovery code.
- **Update failed:** check the connection and retry. A package built locally without the signing key is not accepted by the updater.

## 15. Security boundaries

- No account, server, telemetry, cloud API, or synchronization. The update check requests a version manifest only.
- No app-managed plaintext preview temp files by default, and video playback writes no plaintext temp file.
- The OS, WebView, decoders, swap, crash dumps, and clipboard are outside an absolute zero-plaintext guarantee.
- Ordinary deletion is not secure erasure.
- Checksums detect accidental corruption; they do not authenticate the publisher.
- Unlock throttling is a UX and online-guessing defense, not a cryptographic boundary; it does not stop offline attacks on a copied container.
- Physical two-device recovery, Windows 11 hardware, independent audit, and exhaustive power-loss/antivirus matrices remain untested.
