# Private Vault

[English](README.md) · [中文用户教程](docs/USER_GUIDE.zh-CN.md) · [English user guide](docs/USER_GUIDE.en-US.md) · [发布说明](RELEASE_NOTES.md) · [发布流程](docs/RELEASE.md) · [许可证](LICENSE)

Private Vault V1 是一款本地、免账号的桌面工具，可把单个文件加密为独立完整的 `.pvault` 容器，并解密或验证该容器。它面向 Windows 10/11 x64，使用当前用户安装的 NSIS 安装包。

**不需要账号、服务器、云存储、遥测、自动上传、同步或在线密码找回。** 加密、解密和验证均在本机执行。安装版可选自动检查更新并就地安装；检查只请求版本清单，可在设置中关闭。便携版需手动更新。

> **密码丢失后无法恢复。** 没有重置链接、恢复密钥、后门或服务器副本。请妥善保管 `.pvault` 文件及其密码，并在删除原文件前备份两者。

## 安装

1. 从[项目 Releases](https://github.com/ShiXiongZhiDao/PrivateVault/releases) 下载 Windows x64 安装包（Gitee 镜像：<https://gitee.com/ShiXiongZhiDao/PrivateVault/releases>）。
2. 安装 Microsoft Edge **WebView2 Runtime（x64）**。Private Vault 需要它显示界面。NSIS 安装包配置为在需要时下载 WebView2 引导程序，因此在未安装 WebView2 的电脑上安装可能需要网络。
3. 运行 NSIS 安装包。它仅为**当前 Windows 用户**安装 Private Vault，提供 English 和简体中文。WebView2 的安装独立进行，须遵循 Microsoft 的要求，可能需要管理员批准。
4. 启动 Private Vault。保险箱操作本身不需要网络连接。

发布工作流构建的是未签名 Windows 二进制文件。校验和只能发现意外损坏，不能证明发布者身份。安装前请阅读[发布说明](docs/RELEASE.md)。

## 使用

### 加密文件

1. 打开“加密文件”，选择一个文件并指定输出目录。
2. 选择容器命名方式：保留原名（默认）或使用随机名称。结果以 `.pvault` 结尾。
3. 输入并确认非空密码，或生成随机密码。
4. 开始加密。Private Vault 不修改源文件，并拒绝覆盖已经存在的输出。

应用支持最大 16 TiB 的明文文件。这是应用资源上限，不是 PVLT 交换格式的上限。

### 解密容器

1. 打开“解密文件”并选择 `.pvault` 文件。注册文件关联后，双击 `.pvault` 也可在 Private Vault 中打开。
2. 可选择检查结构。**结构检查不需要密码，也不能证明文件真实完整。**
3. 输入密码并运行预检。它会检查结构，认证包装密钥、Header、Metadata 和 Footer，然后显示恢复文件名和原始大小；此时尚未认证每个数据块，完整解密和完整验证才会执行该步骤。使用高于默认 Argon2id 参数的容器需要明确确认。
4. 选择输出目录并开始解密。已有目标文件绝不会被替换。

### 验证容器

- **检查结构**：无需密码，检查容器布局，但不是完整完整性验证。
- **完整验证**：需要密码，认证 Header、Metadata、Footer 和每个数据块；不会写出解密文件。

密码错误或认证数据损坏会报告为密码或完整性失败。解密失败不会发布最终明文。操作中断后，也可查看并清理临时文件记录。

### 密码与恢复规则

- 恢复只需要 `.pvault` 文件、兼容软件和正确密码，不需要原电脑、账号、数据库或外部密钥文件。
- 密码中的空格和大小写均有意义，不会被去除首尾空白。在接受的输入长度范围内，规范等价且规范化为 NFC 的 Unicode 文本会派生相同密钥。
- 使用较长且唯一的密码。若把生成的密码复制到剪贴板，其他软件可能读取它。
- 独立备份容器，并将密码与容器分开保护。依赖备份前先测试恢复。
- Private Vault 不保护你主动解密后分享或同步的明文，也不能保护已被恶意软件完全控制的电脑。

## 独立恢复

PVLT V1 是公开文档化的交换格式。实现兼容读取器所需的公开资料包括：

- [容器字节布局](docs/FORMAT.md)
- [密钥派生、加密、认证与发布规则](docs/CRYPTO_PROTOCOL.md)
- [Argon2id 接受范围与资源策略](docs/KDF_POLICY.md)
- [版本规则与长期兼容策略](docs/COMPATIBILITY.md)

互操作数据位于 [`crates/vault-testkit/vectors`](crates/vault-testkit/vectors)：

- `pvlt-v1.json`：密码学输入与精确输出。
- `unicode18-nfc.json`：Unicode 18.0.0 NFC 区分测试用例。
- `containers.json`：黄金容器的哈希、大小和测试专用密码。
- `empty.pvault`、`small.pvault`、`small_b.pvault`、`multi.pvault`：确定性测试夹具，包括空文件和多块文件。

`cargo test --workspace --locked` 会运行 Rust 黄金向量测试。独立生成器为 [`generate_vectors.py`](crates/vault-testkit/generate_vectors.py)、 [`generate_containers.py`](crates/vault-testkit/generate_containers.py) 和 [`generate_unicode_vectors.py`](crates/vault-testkit/generate_unicode_vectors.py)。它们使用 `crates/vault-testkit/requirements-vectors.txt` 中固定的 Python 依赖、Node.js，以及测试工具 lockfile 中的 `@noble/ciphers` 2.4.0。Unicode 生成器明确要求 Python 3.13 / Unicode 15.1.0，并需要官方 Unicode 18.0.0 `NormalizationTest.txt` 输入。这些是测试数据和生成器，并非已完成的第三方恢复应用；测试夹具密码不得用于真实数据。

## 构建与测试

### 环境要求

- 桌面构建使用 Windows 10/11 x64。
- Git 与稳定版 Rust 工具链 **1.90 或更新版本**（edition 2024）。
- Node.js **24** 与 pnpm **11.20.0**。
- 带有“使用 C++ 的桌面开发”工作负载的 Microsoft Visual Studio Build Tools，以及 WebView2 Runtime。打包时 Tauri CLI 会获取 NSIS 构建工具。
- Python 3 为可选项，用于发布校验和及独立向量生成。

前端使用 `apps/desktop/package.json` 声明的脚本：`dev`（`vite`）、`build`（`vue-tsc --noEmit && vite build`）、`preview`（`vite preview`）和 `tauri`（`tauri`）。锁定技术栈包括 Tauri 2、Vue 3、Vite 8、TypeScript 6 和 Tailwind CSS 4。Rust 密码学依赖版本锁定在 `Cargo.lock`；发布时不要重新生成 lockfile。

### 命令

在仓库根目录的 PowerShell 中运行：

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
pnpm --dir apps/desktop install --frozen-lockfile
pnpm --dir apps/desktop build
```

前端开发：

```powershell
pnpm --dir apps/desktop dev
```

构建当前用户 NSIS 安装包（配置中的 `beforeBuildCommand` 会运行 `pnpm build`）：

```powershell
pnpm --dir apps/desktop tauri build --bundles nsis
```

安装包和独立可执行文件输出到 Cargo 目标目录，默认是仓库根目录下的 `target/release/`。若设置了 `CARGO_TARGET_DIR`，则使用 `$env:CARGO_TARGET_DIR\release`。

修改解析器或引擎时，可运行有界畸形容器回归与 release 性能往返：

```powershell
cargo run --locked --manifest-path crates/vault-testkit/runner/Cargo.toml --example mutation_runner
cargo run --release -p vault-bench --bin vault-benchmark -- --size-gib 1
```

基准工具会创建临时零填充文件，测量 KDF 与流式操作，验证取消清理，比较源文件与恢复文件的 SHA-256，并在未指定 `--keep` 时删除工作目录。JSON 报告包含 `totalWallSeconds`；在 Windows 上，`cpuUtilizationPercent` 由 `GetProcessTimes` 获取的内核态与用户态 CPU 时间总和除以总墙钟时间得出。非 Windows 系统上该利用率为 `null`，但仍测量墙钟时间；多线程运行时进程 CPU 利用率可能超过 100%。大文件门槛使用 `--size-gib 10`，并需预留足够磁盘空间。

### 校验和

校验和生成器只使用 Python 标准库：

```powershell
python scripts/generate_checksums.py --output SHA256SUMS.txt installer.exe privatevault.exe Private-Vault-1.0.0-source.zip
Get-FileHash -Algorithm SHA256 installer.exe
Get-FileHash -Algorithm SHA256 privatevault.exe
Get-FileHash -Algorithm SHA256 Private-Vault-1.0.0-source.zip
```

将显示的哈希与 `SHA256SUMS.txt` 比较。在装有 GNU coreutils 的系统上，可在同时包含清单及所有列出文件的目录运行 `sha256sum -c SHA256SUMS.txt`。准确的发布工作流见 [docs/RELEASE.md](docs/RELEASE.md)。

## 安全与验证边界

V1 使用每文件随机密钥、Argon2id、HKDF-SHA256、XChaCha20-Poly1305 和 HMAC-SHA256。只有容器全部认证成功后，才发布已认证的明文。这些设计性质不代表软件一定没有漏洞。

本项目不声称已完成独立安全审计。已对五个解析器与长度目标运行有界 ASan/libFuzzer 测试，但这不能证明不存在漏洞。已记录的性能数据只代表测试机器，不代表其他设备的吞吐能力；本项目也不声称已完成物理双设备恢复测试。它不防御已被完全控制的电脑、弱密码或泄露密码、交换文件/缓存等系统残留，也不保护已解密明文被其他程序读取。请阅读 [SECURITY.md](docs/SECURITY.md) 和 [THREAT_MODEL.md](docs/THREAT_MODEL.md)。本软件不作任何保证。

已执行的验收证据汇总见[测试计划](docs/TEST_PLAN.md)。它明确区分已执行检查与无法获得的设备或场景。

## ☕ 赞助作者

如果 Private Vault 对你的数字资产安全有帮助，可以请作者喝杯咖啡——不影响任何功能。
下面的收款码从公开图片仓库加载，不随安装包分发。

| 支付宝 | 微信赞赏 |
| --- | --- |
| <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/alipay.png" width="150" alt="支付宝收款码"> | <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-pay.png" width="150" alt="微信支付收款码"> |

## 📮 联系

- 官网：[shixiongzhidao.cn](https://shixiongzhidao.cn)
- GitHub：[github.com/ShiXiongZhiDao/PrivateVault](https://github.com/ShiXiongZhiDao/PrivateVault)
- Gitee：[gitee.com/ShiXiongZhiDao/PrivateVault](https://gitee.com/ShiXiongZhiDao/PrivateVault)
- 微信公众号：**师兄知道**——软件里「关于」页展示的是同一个。

<img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-official.png" width="560" alt="微信公众号二维码横幅">

## 许可证

Private Vault 采用 **GPL-3.0-or-later**：GNU GPL 第 3 版，或由您选择的任何更新版本。完整许可证和项目声明见 [LICENSE](LICENSE)。分发和修改必须遵守其条款，包括适用的对应源码义务。第三方依赖保留各自许可证。
