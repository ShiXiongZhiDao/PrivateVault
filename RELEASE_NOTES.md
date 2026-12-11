# Private Vault 2.1.6

Private Vault 2.1.6 更新了下载文档与一个依赖项；应用功能与 2.1.5 保持一致。

## 本版要点

- 下载页新增百度网盘与夸克网盘镜像。
- 依赖安全更新。
- 既有格式与数据保持兼容。

## Included

- 当前用户 Windows x64 NSIS 安装包，内置视频引擎。
- 安装包 minisign 签名（`.sig`）与 `latest.json` 更新清单。
- 便携 ZIP：`privatevault.exe`、视频引擎、许可证与 HEVC 提示。
- GitHub / Gitee Release 的对应源码归档。
- SHA-256 校验清单与发布说明。
- 中英文用户教程、格式文档与第三方许可证。

## Requirements and limits

- Windows 10/11 x64，Microsoft Edge WebView2 Runtime，保险箱与恢复目标使用本地 NTFS。
- 无账号、服务器、遥测、云盘 API、同步或在线密码找回。
- 安装版支持应用内更新；便携版手动更新。安装包未做 Authenticode 签名，更新链路由 minisign 保护。
- 关闭主窗口后应用驻留系统托盘；开机自启默认关闭。
- 关于页的公众号与赞助二维码从公开图片仓库加载，离线时只显示文字说明。
- 不支持 Office、CBR/RAR、SVG 预览；不支持 RMVB 与 DRM 内容。
- 备份目的地可用 exFAT/网络盘；保险箱目录不可放在重定向/网络目录。

**密码丢失无法恢复。** 请妥善保存密码，并在删除原文件前验证备份可恢复。

---

本说明只概述版本主题；具体修复、内部实现与测试细节不对外发布。
