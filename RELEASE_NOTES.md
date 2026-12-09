# Private Vault 2.1.1

Private Vault 2.1.1 是 2.1.0 之后的缺陷修复版本，产品范围不变：同一 Windows 桌面应用继续提供阶段一单文件工具与 Manager 私密资产保险箱，安装版支持应用内自动更新。

## 本版要点

- 修复大于 64 MiB 的 PDF 无法打开：整文件请求返回完整内容与真实长度，分块请求按 `Range` 返回 206，PDF.js 可以正常打开与翻页。
- 修复发布产物命名：安装包资产统一为无空格的 `Private.Vault_<版本>_x64-setup.exe`，`SHA256SUMS.txt` 与 `latest.json` 的下载地址和实际资产一致，应用内更新不会再 404。
- 保留 2.1.0 的自动更新、关于页与全部 Manager 功能。

## Updates

- 更新入口在关于页与 Manager 设置页，二者共用同一状态；不自动下载、不弹窗打断。
- 有活动任务时禁止安装；保险箱已解锁时先锁定再安装。安装会终止当前进程并重新启动。
- 便携版没有安装器可执行，只能打开下载页手动更新。
- 本地未配置签名私钥构建的安装包不能被 updater 接受，仅用于本地验证；可更新安装包只在 CI 由签名私钥产出。

## Included

- 当前用户 Windows x64 NSIS 安装包，内置视频引擎。
- 安装包 minisign 签名（`.sig`）与 `latest.json` 更新清单。
- 便携 ZIP：`privatevault.exe`、视频引擎、许可证与 HEVC 提示。
- GitHub / Gitee Release 的对应源码归档。
- SHA-256 校验清单与完整发布说明。
- 中英文用户教程、格式文档与第三方许可证。

## Manager（2.0.0 基线功能）

- PVMV 目录保险箱、PVMH/PVM1/PVO1/PVT1 加密格式。
- 文件/文件夹/PVLT V1 导入，PVLT/明文导出。
- 多文件选择与拖入、Home 顶部实时导入进度、重复内容 SHA-256 预检与跳过。
- 图片、TXT、CBZ、EPUB、PDF、音频内置预览；视频使用独立原生播放窗。
- 原生播放器保证 MP4/MOV/MKV、H.264/HEVC、AAC/AC3；AVI/WMV 尽力支持。
- 视频解密内容不进入 WebView、不写临时明文文件；播放窗默认排除截图/录屏。
- 文件夹、标签、收藏、回收站、元数据搜索与阅读进度。
- 关闭态 PVBK 全量备份、结构/SHA 验证、密码完整认证与原子恢复。
- 单活保险箱、单写多读、自动锁定、锁屏/休眠恢复锁定。

## Requirements and limits

- Windows 10/11 x64，Microsoft Edge WebView2 Runtime，保险箱与恢复目标使用本地 NTFS。
- 无账号、服务器、遥测、云盘 API、同步或在线密码找回。
- 安装版支持应用内更新；便携版手动更新。安装包未做 Authenticode 签名，更新链路由 minisign 保护。
- 不支持 Office、CBR/RAR、SVG 预览；不支持 RMVB 与 DRM 内容；不静默调用外部播放器。
- 备份目的地可用 exFAT/网络盘；保险箱目录不可放在重定向/网络目录。

**密码丢失无法恢复。** 请妥善保存密码，并在删除原文件前验证备份可恢复。

## Validation scope

- Rust 单元/集成/黄金向量、严格 Clippy、全工作区回归（独立 checks workflow）。
- RustSec 审计与前端 pnpm audit；6 条未维护/平台限制 warning 在报告中保留。
- Manager 格式 libFuzzer 目标编译与有界 mutation 回归。
- 10 GiB 流式 SHA-256 往返、100k Manifest/PVO1/KDF 性能复跑。
- 生产 Tauri + 原生播放器端到端：加密视频、原生控件、全屏/恢复、加载中锁定、窗口替换、错误提示、捕获排除。
- 生产 Tauri + WebView2 图片/PDF Range、CBZ/EPUB 资源、PDF.js 渲染、锁定 410。
- 更新清单生成器覆盖版本号、签名一致性、URL 百分号编码与本版要点抽取。

未声称完成：独立安全审计、物理二机、Windows 11 真机、多显示器/跨 DPI、真实硬件解码失败、实体键盘 F/M/Esc、代码签名验证、穷举断电/杀毒矩阵；跨版本自动更新仍需在 `2.1.0` 安装版上由 `2.1.1` 实机验收。

## License

GPL-3.0-or-later。第三方依赖保留各自许可证；PDF.js 许可证与供应商哈希随包提供。
