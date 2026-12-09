# Private Vault

[简体中文](README.zh-CN.md) · [中文用户教程](docs/USER_GUIDE.zh-CN.md) · [English user guide](docs/USER_GUIDE.en-US.md) · [发布说明](RELEASE_NOTES.md) · [Release workflow](docs/RELEASE.md) · [License](LICENSE)

Private Vault V1 is a local, account-free desktop tool for encrypting one file into one self-contained `.pvault` container, decrypting it, and verifying its structure and full cryptographic integrity. It runs on Windows 10/11 x64 and uses a current-user NSIS installer.

**No account, server, cloud storage, telemetry, automatic upload, synchronization, or online password recovery is required.** Encryption, decryption, and verification run locally. Installed builds can optionally check for updates and install them in place; the check only requests the version manifest and can be disabled in Settings. Portable builds update manually.

> **Password loss is unrecoverable.** There is no reset link, recovery key, backdoor, or server copy. Keep the `.pvault` file and its password safely. Back up both before deleting the original file.

## Install

1. Download the Windows x64 installer from the [project releases](https://github.com/ShiXiongZhiDao/PrivateVault/releases) (Gitee mirror: <https://gitee.com/ShiXiongZhiDao/PrivateVault/releases>).
2. Install Microsoft Edge **WebView2 Runtime (x64)**. Private Vault requires it to display the interface. The NSIS installer is configured to download the WebView2 bootstrapper if needed, so installing on a machine without WebView2 may require internet access.
3. Run the NSIS installer. It installs Private Vault for the **current Windows user** and offers English and Simplified Chinese. WebView2 installation is separate and follows Microsoft's requirements, which may include administrator approval.
4. Launch Private Vault. The application itself does not need a network connection for vault operations.

The release workflow builds unsigned Windows binaries. Checksums detect accidental corruption but do not authenticate the publisher. See [release notes](docs/RELEASE.md) before installing.

## Use

### Encrypt a file

1. Open **Encrypt**, select one file, and choose an output directory.
2. Choose a container filename mode: preserve the original name (default) or use a random name. The result ends in `.pvault`.
3. Enter and confirm a non-empty password, or generate a random password.
4. Start encryption. Private Vault leaves the source file unchanged and refuses to overwrite an existing output.

The application accepts plaintext files up to 16 TiB. This is an application resource limit, not a limit of the PVLT interchange format.

### Decrypt a container

1. Open **Decrypt** and select a `.pvault` file. Double-clicking a `.pvault` file can open it in Private Vault when the file association is registered.
2. Optionally inspect its structure. **Structure inspection does not require a password and does not prove authenticity.**
3. Enter the password and run the preflight. It checks structure and authenticates the wrapped key, header, metadata, and footer, then shows the restore filename and original size. It does not yet authenticate every data chunk; full decryption and full verification do. Containers using above-default Argon2id parameters require explicit confirmation.
4. Choose an output directory and start decryption. An existing destination is never replaced.

### Verify a container

- **Inspect structure** checks the container layout without a password; it is not a full integrity check.
- **Full verification** requires the password and authenticates the header, metadata, footer, and every data chunk. It does not write a decrypted file.

A wrong password or damaged authentication data is reported as a password-or-integrity failure. Failed decryption does not publish final plaintext. Temporary-file cleanup can also be reviewed after an interrupted operation.

### Password and recovery rules

- Recovery requires only the `.pvault` file, compatible software, and the correct password—no original computer, account, database, or external key file.
- Password whitespace and letter case are significant; passwords are not trimmed. Within the accepted input limits, canonically equivalent Unicode text normalized to NFC derives the same key.
- Use a long, unique password. If you copy a generated password to the clipboard, other software may be able to read it.
- Keep independent backups of the container and protect the password separately. Test recovery before relying on a backup.
- Private Vault does not protect plaintext after you deliberately decrypt and share or sync it, or a computer already controlled by malware.

## Independent recovery

PVLT V1 is a documented exchange format. The public materials needed to implement a compatible reader are:

- [Container byte layout](docs/FORMAT.md)
- [Key derivation, encryption, authentication, and publication rules](docs/CRYPTO_PROTOCOL.md)
- [Argon2id acceptance and resource policy](docs/KDF_POLICY.md)
- [Versioning and long-term compatibility policy](docs/COMPATIBILITY.md)

Interoperability data lives in [`crates/vault-testkit/vectors`](crates/vault-testkit/vectors):

- `pvlt-v1.json`: cryptographic inputs and exact outputs.
- `unicode18-nfc.json`: Unicode 18.0.0 NFC discriminator cases.
- `containers.json`: hashes, sizes, and test-only passwords for the golden containers.
- `empty.pvault`, `small.pvault`, `small_b.pvault`, and `multi.pvault`: deterministic fixtures, including empty and multi-chunk files.

`cargo test --workspace --locked` runs the Rust golden-vector tests. Independent generators are [`generate_vectors.py`](crates/vault-testkit/generate_vectors.py), [`generate_containers.py`](crates/vault-testkit/generate_containers.py), and [`generate_unicode_vectors.py`](crates/vault-testkit/generate_unicode_vectors.py). They use the pinned Python requirements in `crates/vault-testkit/requirements-vectors.txt`, Node.js, and `@noble/ciphers` 2.4.0 from the testkit's lockfile. The Unicode generator specifically requires Python 3.13 / Unicode 15.1.0 and the official Unicode 18.0.0 `NormalizationTest.txt` input. These are test data and generators, not a finished third-party recovery application; fixture passwords must never be used for real data.

## Build and test

### Prerequisites

- Windows 10/11 x64 for the desktop build.
- Git and a stable Rust toolchain **1.90 or newer** (edition 2024).
- Node.js **24** and pnpm **11.20.0**.
- Microsoft Visual Studio Build Tools with the Desktop development with C++ workload, plus WebView2 Runtime. The Tauri CLI obtains the NSIS build tooling when bundling.
- Python 3 is optional for release checksums and independent vector generation.

The frontend uses the scripts declared in `apps/desktop/package.json`: `dev` (`vite`), `build` (`vue-tsc --noEmit && vite build`), `preview` (`vite preview`), and `tauri` (`tauri`). Its locked stack includes Tauri 2, Vue 3, Vite 8, TypeScript 6, and Tailwind CSS 4. Rust cryptographic versions are locked in `Cargo.lock`; do not regenerate lockfiles for a release.

### Commands

Run these commands from the repository root in PowerShell:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
pnpm --dir apps/desktop install --frozen-lockfile
pnpm --dir apps/desktop build
```

For frontend development:

```powershell
pnpm --dir apps/desktop dev
```

To build the current-user NSIS installer (the configured `beforeBuildCommand` runs `pnpm build`):

```powershell
pnpm --dir apps/desktop tauri build --bundles nsis
```

The bundle and standalone executable are written under the Cargo target directory, normally `target/release/` from the repository root. If `CARGO_TARGET_DIR` is set, use `$env:CARGO_TARGET_DIR\release` instead.

Run the bounded malformed-container regression and a release performance roundtrip when changing parser or engine code:

```powershell
cargo run --locked --manifest-path crates/vault-testkit/runner/Cargo.toml --example mutation_runner
cargo run --release -p vault-bench --bin vault-benchmark -- --size-gib 1
```

The benchmark creates a temporary zero-filled file, measures KDF and streaming operations, verifies cancellation cleanup, compares source/restored SHA-256, and removes its work directory unless `--keep` is supplied. Its JSON reports `totalWallSeconds` and, on Windows, `cpuUtilizationPercent` from `GetProcessTimes` kernel plus user CPU time divided by total wall time. On non-Windows systems, `cpuUtilizationPercent` is `null` while wall time is still measured; process CPU utilization can exceed 100% when multiple threads run. Use `--size-gib 10` for the large-file gate and allow sufficient free disk space.

### Checksums

The checksum generator uses only the Python standard library:

```powershell
python scripts/generate_checksums.py --output SHA256SUMS.txt installer.exe privatevault.exe Private-Vault-1.0.0-source.zip
Get-FileHash -Algorithm SHA256 installer.exe
Get-FileHash -Algorithm SHA256 privatevault.exe
Get-FileHash -Algorithm SHA256 Private-Vault-1.0.0-source.zip
```

Compare the displayed hashes with `SHA256SUMS.txt`. On systems with GNU coreutils, run `sha256sum -c SHA256SUMS.txt` in the directory containing the manifest and all listed files. See [docs/RELEASE.md](docs/RELEASE.md) for the exact release workflow.

## Security and validation boundaries

V1 uses per-file random keys, Argon2id, HKDF-SHA256, XChaCha20-Poly1305, and HMAC-SHA256. Authenticated plaintext is published only after all container authentication succeeds. These design properties are not a guarantee that the software is free of vulnerabilities.

This project does not claim an independent security audit. Bounded ASan/libFuzzer campaigns were run against five parser and length targets; they do not prove the absence of vulnerabilities. Recorded performance results apply only to the test machine and do not establish throughput elsewhere. It also does not claim physical two-device recovery testing. It does not defend against a fully compromised computer, weak or disclosed passwords, operating-system remnants such as swap/cache files, or access to decrypted plaintext. Review [SECURITY.md](docs/SECURITY.md) and [THREAT_MODEL.md](docs/THREAT_MODEL.md). The software is provided without warranty.

Recorded validation evidence is summarized in the [test plan](docs/TEST_PLAN.md). It distinguishes executed checks from unavailable devices and scenarios.

## ☕ Support the Author

If Private Vault helps you keep your digital assets safe, you can buy the author a coffee — it doesn't affect any features.
The donation QR codes below load from a public image repository and aren't bundled with the installer.

| Alipay | WeChat Pay |
| --- | --- |
| <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/alipay.png" width="150" alt="Alipay payment QR code"> | <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-pay.png" width="150" alt="WeChat Pay payment QR code"> |

## 📮 Contact

- Website: [shixiongzhidao.cn](https://shixiongzhidao.cn)
- GitHub: [github.com/ShiXiongZhiDao/PrivateVault](https://github.com/ShiXiongZhiDao/PrivateVault)
- Gitee: [gitee.com/ShiXiongZhiDao/PrivateVault](https://gitee.com/ShiXiongZhiDao/PrivateVault)
- WeChat Official Account: **ShiXiongZhiDao** — the same one shown on the app's About page.

<img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-official.png" width="560" alt="WeChat Official Account QR code banner">

## License

Private Vault is licensed under **GPL-3.0-or-later**: GNU GPL version 3 or, at your option, any later version. The full license and project notice are in [LICENSE](LICENSE). Distribution and modification must comply with its terms, including applicable corresponding-source obligations. Third-party dependencies retain their own licenses.
