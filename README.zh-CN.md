<p align="center"><img src="apps/desktop/src-tauri/icons/icon.png" alt="Private Vault 图标" width="72" height="72"></p>
<h1 align="center">Private Vault 私人数字资产保险箱</h1>
<p align="center"><em>一款本地优先的私人数字资产保险箱，安全存储与管理重要文件，让隐私始终由你掌控。</em></p>
<p align="center"><a href="README.md">English</a> · <strong>简体中文</strong> · <a href="docs/PRODUCT.zh-CN.md">完整产品介绍</a></p>
<p align="center">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-blue" alt="Windows 10/11 x64">
  <img src="https://img.shields.io/badge/docs-zh%20%C2%B7%20en-orange" alt="中英文文档">
  <img src="https://img.shields.io/badge/privacy-local%20only-green" alt="全程本机，不上传">
  <img src="https://img.shields.io/badge/release-v2.1.6-green" alt="v2.1.6">
</p>

<p align="center"><img src="docs/assets/quickstart/01-unlock.png" alt="Private Vault 金库门解锁页" width="880"></p>

## ⬇️ 下载

Windows 10/11 x64。二选一：

| 形态 | 文件 | 说明 | 渠道 |
| --- | --- | --- | --- |
| 安装版 | `PrivateVault_<版本号>_x64-setup.exe` | 按当前用户安装，界面可选简体中文或 English；支持应用内更新 | [Gitee](https://gitee.com/ShiXiongZhiDao/PrivateVault/releases) · [GitHub](https://github.com/ShiXiongZhiDao/PrivateVault/releases) |
| 便携版 | `Private-Vault-<版本号>-portable.zip` | 解压即用；新版本需手动下载 | [Gitee](https://gitee.com/ShiXiongZhiDao/PrivateVault/releases) · [GitHub](https://github.com/ShiXiongZhiDao/PrivateVault/releases) |

**网盘镜像** —— GitHub / Gitee 访问慢时，也可以从第三方网盘获取：

| 网盘 | 链接 | 提取码 |
| --- | --- | --- |
| 百度网盘 | <https://pan.baidu.com/s/1rS9cotngD9lopjQYM8K3DQ> | `0n04` |
| 夸克网盘 | <https://pan.quark.cn/s/c853c4c723d5> | `JFzU` |

网盘为第三方镜像，更新可能滞后；下载后请用发布页的 `SHA256SUMS.txt` 核对 SHA-256 再安装。

## 🗄️ 它是什么

隐藏文件挡不住任何认真想翻的人——它只是没显示在资源管理器里。

Private Vault 是一个 Windows 桌面上的私人数字资产保险箱：照片、视频、合同、工作文件放进去，分类、预览、搜索都在里面完成；锁定之后，它只是一个打不开的文件夹。

加密是它的底座，保险箱才是产品本身。

它有两种形态，同一套密码习惯：

- **保险箱（Manager）** —— 一个目录就是一座保险箱，可以建多个，各自独立密码。锁上之后目录里只剩密文；解锁之后是一个文件管理器，能浏览、预览、搜索、还原。
- **单文件容器（`.pvault`）** —— 把一个文件装进独立的加密容器。拷到 U 盘或另一台电脑，输入密码就能原样恢复，不需要原来的电脑、账号或额外的密钥文件。

两种形态都在本机加密、不上传任何文件。应用只会在检查更新（默认开启，可关闭）和加载关于页二维码图片时联网，从不上传文件或身份信息。

## ✨ 核心能力

- **入库** — 文件、文件夹、多选、整批拖入，重复内容按 SHA-256 自动跳过，顶部有实时进度。
- **浏览** — 图片、TXT、PDF、EPUB、漫画 CBZ、音频不用导出就能直接看，看到哪一页会自动记住。
- **播放** — 视频走独立原生播放窗，MP4/MOV/MKV 与 H.264/HEVC 都能放；明文不进浏览器内核、不落临时文件，播放窗默认排除截图录屏。
- **整理** — 文件夹、标签、收藏、按名称/标签/文件夹搜索、回收站；误删可找回。
- **带走** — 任意单个文件打包成 `.pvault`，格式与协议公开，换台电脑只要密码就能恢复。
- **上锁** — 自动锁定，锁屏或休眠即锁；关掉窗口后常驻托盘，开机自启可选。

## 🖼️ 界面截图

金库门解锁、文件列表、在保险箱内直接预览 PDF，以及单文件加密入口。界面皮肤可切换，下面截图使用默认的至尊黑金皮肤。

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/quickstart/02-files.png" alt="文件列表" width="440"><br><sub>文件列表：分类、标签、缩略图</sub></td>
    <td align="center" width="50%"><img src="docs/assets/quickstart/03-preview.png" alt="在保险箱内预览 PDF" width="440"><br><sub>无需导出即可预览 PDF</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/quickstart/04-single-file.png" alt="单文件加密入口" width="440"><br><sub>单文件加密 / 解密 / 验证</sub></td>
    <td align="center" width="50%"><img src="docs/assets/quickstart/unlock.webp" alt="解锁过程" width="440"><br><sub>解锁：转盘 → 开门 → 进入保险箱 · <a href="docs/assets/quickstart/unlock.mp4">▶ MP4</a></sub></td>
  </tr>
</table>

上面的解锁动画是 14 秒的 WebP 循环（全彩）；下方 MP4 链接为原始录屏。

## 🚀 快速开始

1. **建库** — 打开程序，选一个本地目录，设好密码。想留后路就在这一步生成恢复码。
2. **入库** — 把文件或文件夹拖入窗口，进度条走完即完成加密落盘。
3. **上锁** — 点锁定回到金库门；下次输入密码才进得去。

只想带走单个文件：走「加密文件」页，选文件 → 设密码 → 生成 `.pvault`。源文件保持不动，已存在的输出不会被覆盖。

完整步骤：[中文用户教程](docs/USER_GUIDE.zh-CN.md) · [English user guide](docs/USER_GUIDE.en-US.md)。

## ⚡ 速度与安全

解锁保险箱会完整跑一次 Argon2id 密钥派生：保险箱默认 256 MiB，在 2015 年的四核笔记本上约 0.7 秒；`.pvault` 容器默认 64 MiB，约 0.17 秒。1 GiB 资产：加密约 18 秒、解密约 14 秒、完整验证约 3 秒——同一台机器实测，你的机器可能更快或更慢。保险箱内的预览是按需解密，不会先把整个保险箱解开。

**没有后门，也没有绕过认证的路。** 容器里任何一个字节被改动，验证都会失败；只有全部认证通过，才会写出明文。所以攻击者唯一能做的是猜密码，而每次猜测都要完整跑一遍 Argon2id——`.pvault` 默认 64 MiB、约 0.17 秒，保险箱默认 256 MiB、约 0.7 秒。这一点很关键：它让暴力枚举受内存带宽限制，堆显卡也换不来每秒几百万次。

| 密码长什么样 | 穷举耗时（`.pvault` 默认参数，单核，约每秒 6 次） |
| --- | --- |
| 6 位纯数字 | 约 2 天 |
| 8 位小写字母 | 千年量级 |
| 12 位大小写 + 数字 | 17 万亿年 |

保险箱默认的 256 MiB 参数让每次猜测的成本约提高到 4 倍，所以这张表是偏保守的情形。

结论很直接：**密码强度就是全部安全性。** 用密码管理器生成 12 位以上的随机密码，这件事就没有实际风险。格式、协议和测试向量全部公开，任何人都能独立复核有没有后门——这是它比闭源加密软件更可信的地方。

**放到网盘会怎样**：容器是密文，网盘的内容指纹比对对不上原始文件，所以不会因为“它是什么内容”被识别。但这不等于不会被处置——平台仍可能按账号行为、文件名或举报处理；能不能公开分享，取决于你放的内容本身是否合法。另外，上传等于把密文交给第三方，能不能打开只看密码；恢复码和备份不要放在同一个网盘里。

## ⚠️ 你需要知道的

- 恢复码只在生成时显示一次。Windows 剪贴板历史、云剪贴板、剪贴板管理工具可能留存复制内容，请离线保存；泄露恢复码等于交出整个保险箱。
- 恢复只需要 `.pvault` 或保险箱目录，加上密码（或已配置的恢复码），不需要原来的电脑。
- 密码里的空格和大小写都算数，不会被自动去掉。Office 文档目前只能存放，不能预览。
- 安装包未做 Authenticode 签名，SmartScreen 或杀毒软件可能提示。请核对发布页提供的 SHA-256；校验和不是数字签名。
- 本项目不声称已完成独立安全审计。完整边界、不支持项与校验和说明见[发布说明](RELEASE_NOTES.md) · [安全说明](docs/SECURITY.md) · [威胁模型](docs/THREAT_MODEL.md)。

## 🔧 从源码构建

需要 Rust 1.90+、Node.js 24、pnpm 11.20、VS Build Tools 与 WebView2。三条命令跑通全部检查并打出安装包：

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
pnpm --dir apps/desktop tauri build --bundles nsis
```

完整环境要求、发布流程、容器格式与加密协议见 [RELEASE.md](docs/RELEASE.md)、[FORMAT.md](docs/FORMAT.md)、[CRYPTO_PROTOCOL.md](docs/CRYPTO_PROTOCOL.md)。

## 📄 许可

**GPL-3.0-or-later**，完整条款见 [LICENSE](LICENSE)。第三方依赖保留各自许可证。

## ☕ 赞助作者

不影响任何功能。收款码从公开图片仓库加载，不随安装包分发。

| 支付宝 | 微信赞赏 |
| --- | --- |
| <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/alipay.png" width="150" alt="支付宝收款码"> | <img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-pay.png" width="150" alt="微信支付收款码"> |

## 📮 联系

- 官网：[shixiongzhidao.cn](https://shixiongzhidao.cn)
- GitHub：[github.com/ShiXiongZhiDao/PrivateVault](https://github.com/ShiXiongZhiDao/PrivateVault)
- Gitee：[gitee.com/ShiXiongZhiDao/PrivateVault](https://gitee.com/ShiXiongZhiDao/PrivateVault)
- 微信公众号：**师兄知道** —— 更多好玩有趣等你来

<img src="https://raw.githubusercontent.com/ShiXiongZhiDao/BrandAssets/main/images/about/wechat-official.png" width="560" alt="微信公众号二维码横幅">
