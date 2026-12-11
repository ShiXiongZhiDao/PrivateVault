<p align="center"><img src="apps/desktop/src-tauri/icons/icon.png" alt="Private Vault icon" width="72" height="72"></p>
<h1 align="center">Private Vault</h1>
<p align="center"><em>Your digital assets. Your privacy.</em></p>
<p align="center"><strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="docs/PRODUCT.en-US.md">Full product overview</a></p>
<p align="center">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-blue" alt="Windows 10/11 x64">
  <img src="https://img.shields.io/badge/docs-en%20%C2%B7%20zh-orange" alt="English and Chinese docs">
  <img src="https://img.shields.io/badge/privacy-local%20only-green" alt="Runs entirely on your machine">
  <img src="https://img.shields.io/badge/release-v2.1.6-green" alt="v2.1.6">
</p>

<p align="center"><img src="docs/assets/quickstart/01-unlock.png" alt="Private Vault door" width="880"></p>

## ⬇️ Download

Windows 10/11 x64. Pick one:

| Form | File | Notes | Where |
| --- | --- | --- | --- |
| Installer | `PrivateVault_<version>_x64-setup.exe` | Installs for the current user; UI in English or Simplified Chinese; supports in-app updates | [Gitee](https://gitee.com/ShiXiongZhiDao/PrivateVault/releases) · [GitHub](https://github.com/ShiXiongZhiDao/PrivateVault/releases) |
| Portable | `Private-Vault-<version>-portable.zip` | Unzip and run; new versions must be downloaded manually | [Gitee](https://gitee.com/ShiXiongZhiDao/PrivateVault/releases) · [GitHub](https://github.com/ShiXiongZhiDao/PrivateVault/releases) |

**Mirrors** — if GitHub or Gitee is slow, third-party mirrors also carry the release:

| Mirror | Link | Code |
| --- | --- | --- |
| Baidu Pan | <https://pan.baidu.com/s/1rS9cotngD9lopjQYM8K3DQ> | `0n04` |
| Quark | <https://pan.quark.cn/s/c853c4c723d5> | `JFzU` |

Mirrors are third-party services and may lag behind the release; check the SHA-256 in `SHA256SUMS.txt` from the release page before installing.

Windows 11 includes WebView2; if it is missing, the installer downloads it, so a first install may need internet. Encryption and decryption themselves never need a network.

**Write down your password.** A vault can generate a recovery code as a spare key — it is shown once, cannot be shown again, and stays valid until you regenerate it. A single-file `.pvault` has no spare: lose the password and that container is gone for good. Confirm that both the container and the password work before you delete the source file.

## 🗄️ What it is

Hiding a file stops nobody who is actually looking; a hidden file simply does not appear in Explorer.

Private Vault is a personal digital-asset vault for Windows: put photos, videos, contracts and work files in, then sort, preview and search them from inside. Locked, it is just a folder that will not open. Encryption is the foundation; the vault is the product.

Two forms, one set of password habits:

- **Vault (Manager)** — one directory becomes one vault. You can keep several, each with its own password. Locked, the directory holds only ciphertext; unlocked, it is a file manager that browses, previews, searches and restores.
- **Single-file container (`.pvault`)** — pack one file into a self-contained encrypted container. Copy it to a USB stick or another computer and the password alone restores it — no original machine, no account, no extra key file.

Both forms encrypt on your machine and upload nothing. The app connects only to check for updates (on by default, and can be turned off) and to load the About page QR images; it never uploads files or identity.

## ✨ What it does

- **Bring files in** — files, folders, multi-select, batch drag-and-drop; duplicate content is skipped by SHA-256 and progress is shown at the top.
- **Browse without exporting** — images, TXT, PDF, EPUB, comic CBZ and audio open in place, and the last page you read is remembered.
- **Play video natively** — MP4/MOV/MKV with H.264/HEVC render in a separate native player window; plaintext never enters the browser engine, no temporary plaintext is written, and that window is excluded from screen capture by default.
- **Organize** — folders, tags, favorites, search across names, tags and folders, and a recycle bin that can bring deleted items back.
- **Carry it away** — pack any single file into a `.pvault`; the format and protocol are public, so another computer with the password can restore it.
- **Lock itself** — automatic lock, immediate lock on screen lock or resume; the app stays in the system tray after you close the window, with optional start-at-login.

## 🖼️ Screenshots

The vault door, the file list, a PDF previewed inside the vault, and the single-file encrypt entry. Skins are switchable; the shots below use the default black-and-gold skin.

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/quickstart/02-files.png" alt="File list" width="440"><br><sub>File list: categories, tags, thumbnails</sub></td>
    <td align="center" width="50%"><img src="docs/assets/quickstart/03-preview.png" alt="PDF preview inside the vault" width="440"><br><sub>Preview a PDF without exporting it</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/quickstart/04-single-file.png" alt="Single-file encrypt entry" width="440"><br><sub>Single-file encrypt / decrypt / verify</sub></td>
    <td align="center" width="50%"><img src="docs/assets/quickstart/unlock.webp" alt="Unlocking the vault" width="440"><br><sub>Unlock: dial → door → inside the vault · <a href="docs/assets/quickstart/unlock.mp4">▶ MP4</a></sub></td>
  </tr>
</table>

The unlock clip above loops as an animated WebP (14 s, full colour); the MP4 link under it is the original recording.

## 🚀 Quick start

1. **Create a vault** — open the app, pick a local directory, set a password. Generate a recovery code here if you want a spare key.
2. **Bring files in** — drag files or folders into the window; when the progress bar finishes, they are encrypted on disk.
3. **Lock it** — click lock to return to the vault door; the password is required next time.

For a single file instead: open **Encrypt**, choose the file, set a password, produce a `.pvault`. The source file is left untouched and an existing output is never overwritten.

Full steps: [English user guide](docs/USER_GUIDE.en-US.md) · [中文用户教程](docs/USER_GUIDE.zh-CN.md).

## ⚡ Speed and security

Unlocking a vault runs its Argon2id key derivation once: the vault default is 256 MiB, about 0.7 s on a 2015 quad-core laptop. A `.pvault` container uses 64 MiB and about 0.17 s. For a 1 GiB asset: encrypt about 18 s, decrypt about 14 s, full verification about 3 s — same machine, so yours may be faster or slower. Previews inside a vault are decrypted on demand; the whole vault is never unlocked up front.

**There is no backdoor and no way around authentication.** Change any single byte in a container and verification fails; plaintext is only written after every authentication check passes. That leaves guessing the password as the only attack, and each guess has to run a full Argon2id pass — 64 MiB and about 0.17 s for a `.pvault`, 256 MiB and about 0.7 s for a vault at the defaults. That matters: it puts brute force behind a memory-bandwidth wall, so stacking GPUs does not buy millions of guesses per second.

| Password | Exhaustive search (`.pvault` defaults, single core, about 6 guesses/s) |
| --- | --- |
| 6 digits | about 2 days |
| 8 lowercase letters | on the order of a thousand years |
| 12 characters, mixed case + digits | 17 trillion years |

A vault's 256 MiB default makes every guess about four times as expensive, so this table is the conservative case.

The conclusion is blunt: **password strength is the whole of your security.** A 12-character random password from a password manager puts this out of practical reach. The format, protocol and test vectors are all public, so anyone can independently check for a backdoor — that is what makes this more trustworthy than a closed-source encryption tool.

**What about cloud drives?** A container is ciphertext, so content fingerprinting cannot match it against the original file — it will not be identified by *what it contains*. That is not the same as being safe from action: platforms may still act on account behavior, file names or reports, and whether you may share something publicly depends on whether the content itself is lawful. Uploading also hands the ciphertext to a third party; only the password decides who can open it. Keep the recovery code and the backup out of the same cloud account.

## ⚠️ What you should know

- A recovery code is shown exactly once. Windows clipboard history, cloud clipboard and clipboard managers may retain copied text — store it offline. Leaking the code is the same as handing over the whole vault.
- Restoring needs only the `.pvault` or the vault directory plus the password (or a configured recovery code). The original computer is not needed.
- Spaces and letter case in a password are significant and are never trimmed. Office documents can currently be stored but not previewed.
- The installer is not Authenticode-signed, so SmartScreen or antivirus software may warn. Verify the SHA-256 published with the release; a checksum is not a digital signature.
- This project does not claim an independent security audit. For the full boundary, unsupported items and checksums, see the [release notes](RELEASE_NOTES.md) · [security notes](docs/SECURITY.md) · [threat model](docs/THREAT_MODEL.md).

## 🔧 Build from source

You need Rust 1.90+, Node.js 24, pnpm 11.20, VS Build Tools and WebView2. Three commands run every check and produce the installer:

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
pnpm --dir apps/desktop tauri build --bundles nsis
```

Full requirements, the release workflow, the container format and the crypto protocol are in [RELEASE.md](docs/RELEASE.md), [FORMAT.md](docs/FORMAT.md) and [CRYPTO_PROTOCOL.md](docs/CRYPTO_PROTOCOL.md).

## 📄 License

**GPL-3.0-or-later**. The full terms are in [LICENSE](LICENSE). Third-party dependencies keep their own licenses.

## ☕ Support the author

It does not affect any feature. The QR codes below load from a public image repository and are not bundled with the installer.

| Alipay | WeChat Pay |
| --- | --- |
| <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/alipay.png" width="150" alt="Alipay QR code"> | <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-pay.png" width="150" alt="WeChat Pay QR code"> |

## 📮 Contact

- Website: [shixiongzhidao.cn](https://shixiongzhidao.cn)
- GitHub: [github.com/ShiXiongZhiDao/PrivateVault](https://github.com/ShiXiongZhiDao/PrivateVault)
- Gitee: [gitee.com/ShiXiongZhiDao/PrivateVault](https://gitee.com/ShiXiongZhiDao/PrivateVault)
- WeChat Official Account: **ShiXiongZhiDao** — the same one shown on the app's About page.

<img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-official.png" width="560" alt="WeChat Official Account QR code banner">
