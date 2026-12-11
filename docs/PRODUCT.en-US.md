<p align="center"><img src="../apps/desktop/src-tauri/icons/icon.png" alt="Private Vault icon" width="64" height="64"></p>
<h1 align="center">Private Vault</h1>
<p align="center"><em>Your digital assets, in your hands.</em></p>
<p align="center">Your Files. Your Keys. Your Control.</p>
<p align="center">Local-first · Privacy-focused · Open Source</p>

<p align="center"><img src="assets/quickstart/01-unlock.png" alt="Private Vault door" width="880"></p>

## 1. What Private Vault is

Private Vault is a personal digital-asset vault: put important files, photos, videos and documents into an encrypted space, then sort, preview and search them from inside, and back the whole vault up as one encrypted snapshot. Locked, it is a folder that will not open.

It is not an encryption program wearing a safe's paint job — **the vault is the product; encryption is its foundation.**

It comes in two forms:

- **Vault (Manager)** — one directory becomes one vault. You can keep several, each with its own password, and only one is unlocked at a time.
- **Single-file container (`.pvault`)** — one file packed into a self-contained encrypted container. Copy it to a USB stick, an external drive or another computer and the password alone restores it.

Everything runs on your machine: no account, no upload to any server, encryption and verification done locally. There is no cloud key, so nobody can open your vault for you — including us.

## 2. Why it exists

Our computers hold a lot we would rather not have casually browsed: family photos, scanned IDs, contracts, medical reports, unfinished drafts, a client's raw footage.

Today that material has two possible homes. Either it sits in the clear on a disk or in a cloud drive, where anyone who gets the device or the account sees all of it — or it disappears into archive files, and you can no longer remember which archive holds what, or find a photo without unpacking three of them first.

Hidden files stop nobody who is actually looking; they simply do not appear in Explorer.

What we wanted to build is simple: **a place you would trust with the things that matter, long term.** Safe enough that after locking it even you need a password, and usable enough that once inside you browse, preview and organize the way you would in a normal folder — instead of decrypting a pile of files every time.

Safety and usability are usually presented as a trade-off. Private Vault puts them in the same room.

## 3. Principles

**Privacy first** — your data is yours. No account, no handing files to a server, no online service needed to encrypt.

**Local first** — encryption, decryption and verification run locally. Core features need no network, no self-hosted server, no cloud key escrow.

**Security first** — modern cryptography for encryption and authentication, with the container format, key-derivation rules and test vectors published so anyone can check them.

Security is not a slogan; it is engineering that someone else can inspect.

## 4. The vault

The vault is both the entry point and the unit of the product.

- **Create and open** — point at a local directory and set a master password. Several vaults are allowed, each independent; only one unlocks at a time, so unlocked state never bleeds across vaults.
- **Locked means unreadable** — once locked, the directory holds ciphertext only. Explorer can see the files exist, but cannot open them or tell what they are.
- **Automatic lock** — locks after a period of inactivity, and immediately after screen lock or resume from sleep.
- **Tray and startup** — closing the window leaves the app in the system tray; start-at-login is optional.
- **Appearance** — switchable skins; the vault door is a replaceable visual shell.
- **A spare key** — an optional recovery code, generated when you create the vault or later in Settings, unlocks the vault if you forget the password. It is shown once and stays valid until you regenerate it; using it to unlock requires setting a new password.

Three steps to start:

1. **Create the vault** — pick a directory, set a password, generate a recovery code if you want a spare key.
2. **Bring files in** — drag files or folders into the window; when the progress bar finishes they are encrypted on disk.
3. **Lock it** — back to the vault door; the password is required next time.

## 5. Managing files

Inside a vault is a file manager, not a list of encrypted names.

- **Import** — files, folders, multi-select, batch drag-and-drop; existing PVLT containers can be imported directly; duplicate content is skipped after a SHA-256 pre-check, with live progress at the top.
- **Organize** — folders, tags and favorites, arranged the way you think.
- **Search** — by name, tag or folder, so you do not have to remember where a file lives.
- **Delete safely** — deletions go to a recycle bin, so a mistake is recoverable.
- **Batch work** — batch single-file encryption with a task queue; progress is as visible as it is for one file.

## 6. Previewing files

Files open inside the vault; you never have to decrypt them out to a folder first.

- **Images** — viewed in place, with wheel zoom (Ctrl + wheel always zooms).
- **Video** — a separate native player window renders MP4 / MOV / MKV with H.264 / HEVC; plaintext never enters the browser engine, no temporary plaintext file is written, and that window is excluded from screen capture by default.
- **Documents** — PDF (built-in PDF.js), TXT, Markdown (plain text).
- **Books and comics** — EPUB and CBZ.
- **Audio** — built-in playback.
- **Progress memory** — the page you reached or the minute you stopped at is remembered.

**Office documents can currently be stored but not previewed**; double-clicking says so plainly. Export the file if you need to read it.

## 7. Cryptography

| Technology | Purpose |
| --- | --- |
| Argon2id | Password-based key derivation: 256 MiB / 3 iterations / single thread for vaults; 64 MiB for `.pvault` containers |
| HKDF-SHA256 | Key derivation and expansion |
| XChaCha20-Poly1305 | Data encryption and authentication |
| HMAC-SHA256 | Integrity authentication of header, metadata and footer |
| Rust | Crypto core implementation |

Each asset has its own data key, and every critical field in a container is under authentication; plaintext is written only after all checks pass. Change any single byte and verification fails.

A single-file container is self-contained: encryption never modifies the source file and never overwrites an existing output, and streaming keeps the application-level plaintext limit at 16 TiB. Decryption starts with a preflight; structure inspection needs no password but does not prove integrity, while full verification authenticates every chunk and writes no plaintext.

PVLT V1 is a documented interchange format with golden test vectors and fixtures, so a third party can implement a compatible reader. The layout is in [FORMAT.md](FORMAT.md); the protocol and publication rules are in [CRYPTO_PROTOCOL.md](CRYPTO_PROTOCOL.md).

In implementation, the core is Rust and the desktop shell is Tauri 2 + Vue 3, with the UI separated from cryptography, container format and file handling so each can be reviewed on its own. End-to-end encrypted sync across devices remains future work.

## 8. Privacy

- No account and no server-side user system.
- No file upload and no automatic cloud sync.
- No telemetry; usage data is not collected.
- No online password recovery and no server-side key escrow.
- Installed builds check for updates once after startup (default on, can be disabled in Settings). Portable builds can check too, but cannot install in place; they open the download page. No identity, filenames or vault data are uploaded.

One thing to be clear about: local encryption protects the fact that files are encrypted on disk. It does not protect plaintext you deliberately export or share, nor a computer already fully controlled by malware, nor swap files, caches and crash dumps, nor content that someone has photographed or screenshotted.

## 9. Backup and recovery

**Vault backup** — a full backup (PVBK) can be taken while the vault is locked. Restoring first validates structure, compares hashes and fully authenticates the password or recovery code, then publishes atomically; a failure leaves no half-restored vault.

**Carrying it elsewhere** — a `.pvault` container can be copied to a USB stick, an external drive or a cloud folder. With compatible software and the password, another computer restores it — no original device, no account, no extra key file.

**Long-term storage** — backup destinations may be exFAT or a network drive; the vault directory itself must live on a local NTFS path, not a redirected or network location.

The one-line warning: **keep the backup and the password apart.** Never store the recovery code in the same cloud account as the backup — that is putting the key and the lock in one pocket.

## 10. Boundaries and disclaimers

**Lose the password and the data is gone.** No reset link, no backdoor, no server-side copy. A single-file `.pvault` has only the password; a vault can fall back on a recovery code, but the code is shown only once (you can regenerate it while you still know the password).

Also stated plainly:

- **No independent third-party security audit has been completed.** The bounded fuzzing and performance measurements that were run are not an audit conclusion and are not a warranty.
- Not defended against: a fully compromised computer, weak or already-leaked passwords, keyloggers, clipboard theft.
- No guarantee of physical erasure on SSDs, in swap files, hibernation files or crash dumps.
- Previews do not support Office documents, CBR/RAR archives or SVG; video does not support RMVB or DRM-protected content.
- Spaces and letter case in a password are significant and are never trimmed.
- Confirm the container restores correctly before deleting the original, and test a restore before relying on a backup.

## 11. Where to find it

Private Vault is released under **GPL-3.0-or-later**; the source, the format specification and the test vectors are public.

- GitHub: <https://github.com/ShiXiongZhiDao/PrivateVault>
- Gitee: <https://gitee.com/ShiXiongZhiDao/PrivateVault>
- Website: <https://shixiongzhidao.cn/apps/>
- Releases: <https://github.com/ShiXiongZhiDao/PrivateVault/releases>
- Mirrors: [Baidu Pan](https://pan.baidu.com/s/1rS9cotngD9lopjQYM8K3DQ) (code `0n04`) · [Quark](https://pan.quark.cn/s/c853c4c723d5) (code `JFzU`)

Mirror downloads are third-party copies and may lag behind the release; verify them against `SHA256SUMS.txt` from the release page before installing.

Further reading: [user guide](USER_GUIDE.en-US.md) · [security notes](SECURITY.md) · [threat model](THREAT_MODEL.md) · [format](FORMAT.md) · [release notes](../RELEASE_NOTES.md)

---

**Private Vault**

Your Files. Your Keys. Your Control.

Your files stay your files. The keys stay yours.

*Private Vault — Protect What Matters.*
