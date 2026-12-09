# Private Vault 架构 V1

**状态：** P0 待验收。目标：核心密码学与文件引擎可脱离 Tauri 独立编译、测试和复用。

## 1. Workspace

```text
PrivateVault/
├── apps/desktop/                 # Tauri 应用（由现有脚手架迁入）
│   ├── src/
│   │   ├── components/
│   │   ├── views/
│   │   ├── composables/
│   │   ├── stores/
│   │   ├── services/
│   │   ├── types/
│   │   └── router/
│   └── src-tauri/
├── crates/
│   ├── vault-security/
│   ├── vault-crypto/
│   ├── vault-format/
│   ├── vault-io/
│   ├── vault-engine/
│   ├── vault-core/
│   └── vault-testkit/
├── docs/
├── tests/
├── Cargo.toml
└── Cargo.lock
```

现有根目录脚手架在 P1 初始化时迁入 `apps/desktop`，删除 greet 示例，建立 workspace。默认构建输出沿用本机已有的独立构建目录（可用 `CARGO_TARGET_DIR` 指定），不把构建产物纳入源码。

## 2. Crate 边界

| Crate | 职责 | 不得依赖 |
|---|---|---|
| `vault-security` | 安全错误类型、敏感类型约定、脱敏与诊断规则 | Tauri、Vue、网络 |
| `vault-crypto` | Argon2id、HKDF、AEAD、HMAC、随机数、密钥清理 | 文件路径、UI、数据库 |
| `vault-format` | Header/Metadata/Chunk/Footer 编码解析、AAD 规范化、结构校验 | Tauri、网络、保险箱数据库 |
| `vault-io` | 流式 IO、临时文件、磁盘检查、文件名安全、原子发布、清理日志 | UI、网络 |
| `vault-engine` | 加密/解密/验证任务、分块、进度、取消、失败清理 | Tauri、网络 |
| `vault-core` | 稳定公开 API、任务会话与状态 | Tauri 类型、内部密钥暴露 |
| `vault-testkit` | 固定向量、测试夹具、篡改与黄金容器 | 生产密钥生成 |
| `vault-bench` | release 性能与资源测量 | UI、生产密钥生成 |
| `vault-mutation-runner` | 独立的有界畸形容器回归 | UI、生产密钥生成 |

依赖方向：

```text
security <- crypto
security <- format
security <- io
crypto + format + io + security -> engine
engine + security -> core
crypto -> testkit
format + security -> mutation runner
engine + io + crypto + security -> bench
core -> desktop
```

禁止反向依赖。`vault-format` 不依赖保险箱数据库；`vault-engine` 不依赖网络；任何 crate 都不得依赖 Vue。

## 3. 稳定核心 API

```text
TaskManager::inspect_container(path) -> StructureReport
TaskManager::preflight_decrypt(path, password) -> PreflightInfo
TaskManager::encrypt_file(request) -> TaskHandle
TaskManager::decrypt_file(preflight, output_dir) -> TaskHandle
TaskManager::verify_container(path, password) -> TaskHandle
TaskHandle::cancel()
TaskHandle::status()
```

- `PreflightInfo` 只向前端返回经过校验的一次性会话 ID、安全文件名和文件信息；内部 `DecryptPreflight` 由 `TaskManager` 保管。它保持同一个源文件句柄打开，并保存已验证 Header/Metadata、DEK 和子密钥。完整解密继续使用该句柄，不按路径重新打开文件；即使源文件被原地修改，也必须重新验证 Header、Footer 与每个 Chunk。需要事件回调的 Tauri 命令使用 `start_encrypt`、`start_decrypt`、`start_verify`，稳定便捷 API 返回 `TaskHandle`。
- 预检令牌短时有效、单次使用、不可序列化到前端。任务成功、失败、取消或超时均消费令牌并关闭源句柄、清理密钥；并发重复消费必须失败。
- 公开 API 不返回 DEK、KEK、子密钥、Argon2 输出或内部密钥缓冲。
- `inspect_container` 不需要密码，且绝不宣称完成真实性验证。

## 4. 任务模型

V1 全局只允许一个加密、解密或验证任务。预检阶段同样占用单任务槽，完成后释放槽并留下一次性解密会话。

```text
Pending -> Running -> Completed
                 -> Cancelling -> Cancelled
                 -> Failed
```

取消检查点位于每个分块、流式读写和发布前。Argon2id 当前一次调用不可中断；取消请求在派生完成后立即生效，并清理所有临时资源。

进度事件至少每 100 ms 推送一次，包含任务 ID、类型、状态、已处理字节、总字节、百分比、速度和预计剩余时间。速度和 ETA 使用滑动平均，不承诺精确。

## 5. Tauri 命令

```text
select_input_file
select_output_directory
inspect_container
preflight_decrypt
start_encrypt
start_decrypt
start_verify
cancel_task
get_task_status
open_output_directory
```

ADR-0040 额外注册 `is_installed_build` 与 `open_release_page`；更新检查、下载与安装由 `tauri-plugin-updater` 提供，不经过自定义命令。

事件：

```text
task://progress
task://completed
task://failed
task://cancelled
```

`get_task_status` 用于页面恢复和事件丢失兜底。命令参数在 Rust 边界校验。密码只通过必要命令传递，绝不进入 Pinia 持久化状态、localStorage、IndexedDB、日志或诊断输出。

## 6. Windows 临时文件与原子发布

V1 冻结采用 **`SetFileInformationByHandle` + `FileRenameInfo` + `ReplaceIfExists = FALSE`**：

1. 在最终输出目录独占创建 `.pvault-tmp-<32hex>.tmp`，`CREATE_NEW` 语义。
2. 尽可能设置仅当前用户可访问的 ACL。
3. 写入完成后调用 `FlushFileBuffers`。
4. 用保留 `DELETE` 权限的临时文件句柄设置 `FILE_RENAME_INFO`，目标为同目录最终路径，禁止替换。
5. 目标存在时原子失败，不删除目标、不重试覆盖。
6. 失败时删除临时文件；删除失败保留安全错误与路径供用户处理。

放弃 `std::fs::rename`（Windows 上可能替换目标）、`MoveFileExW` 替换语义和“硬链接后删除临时文件”（不支持 exFAT 等介质）。

清理日志使用 Windows DPAPI 按当前用户加密，仅记录任务 ID 和临时路径，用于崩溃后提示清理；它不是操作日志。只有正式发布成功或确认临时文件已删除时才移除对应记录；清理失败时保留加密记录，供下次启动继续提示。启动时验证路径仍符合本软件临时命名规则且属于当前用户，再由用户确认清理。

## 7. 文件名与路径安全

- 解密只使用 Metadata 中的文件名，不恢复完整路径。
- 拒绝空名、`.`、`..`、分隔符、控制字符、Windows 保留名、尾随点/空格和超长名。
- 不可用文件名回退为 `decrypted_<fileid>.bin`。
- 临时文件和目标位于同一目录/卷。
- 字符串清理不是唯一边界；结合独占创建、句柄重命名和不替换语义处理竞争。
- 最终路径存在时始终失败。

## 8. 前端

- Vue 3 + TypeScript + Vue Router（hash 模式）+ Pinia + Vue I18n。
- Tailwind CSS，不引入 Element Plus 等重型 UI 库。
- 组件不直接散落 `invoke`；统一经 `services/tauri.ts` 调用。
- Pinia 只保存任务状态、设置和非敏感 UI 状态。密码留在表单组件局部 ref，结束立即清空。
- 设置以非敏感 JSON 保存：主题、语言、完成后打开目录、默认文件名模式。
- 密码生成器使用 Web Crypto CSPRNG，默认 20 位，16/20/24/32 可选，排除易混字符。
- 强度提示使用本地长度与字符种类启发式，不联网、不引入大型词典。

## 9. Tauri 安全配置

- Capabilities 最小化：仅必要 dialog、事件和受控 opener 权限。
- 不加载远程内容，不使用 shell 插件、eval 或任意文件系统 API。
- 严格 CSP，禁止 object/frame，限制 connect-src 为本机 IPC。
- 单实例运行；启动参数或文件关联传入的 `.pvault` 路径校验后转给解密页。
- `.pvault` 关联由 NSIS 写入 HKCU，按当前用户安装，不需要管理员权限。
- 应用图标和窗口视觉在 P4 前以静态稿确认。

## 10. 构建与验证

```text
pnpm install
pnpm dev
pnpm tauri dev
pnpm build
pnpm tauri build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

P6 增加 `cargo audit`、fuzz 目标、大文件测试与 Windows 集成测试。任何加密相关依赖升级必须重跑 V1 向量。
