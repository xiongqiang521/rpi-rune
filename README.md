# RPI Rune

**Windows 优先、纯 Rust 的编码智能体桌面工作台。**

RPI Rune 以 **rpi**（C:/code/rust/pi-rust）作为 Agent Runtime，以 [Rune](https://github.com/anomalyco/rune) 作为 GPU 原生 GUI 框架，目标是把 rpi 的会话、工具、Skills、插件能力做成一个可日常使用的桌面应用，并补齐 MCP、项目管理和 Windows 分发。

> 当前状态：**M6 第一切片已构建并通过端到端验证**。已有真实 Provider、项目/JSONL 会话、工具与审批、工具卡/Diff、文件浏览、Skills 管理、项目信任门控与 Skill 启停/模型可见；MCP、插件、Keyring、Git 仍在后续阶段。

## 文档

- [需求与设计文档](docs/requirements-design.md) —— 产品范围、交互、架构、IPC、MCP/插件/Skills、安全、性能、测试、里程碑与验收标准
- [M0 实现说明](docs/m0-implementation.md) —— IPC 与 Rune 渲染纵向切片
- [M1 实现说明](docs/m1-implementation.md) —— 项目注册、JSONL 会话、历史重载与验证
- [M2 实现说明](docs/m2-implementation.md) —— 真实 Provider、工具注册、审批与验证
- [M3 实现说明](docs/m3-implementation.md) —— 工具卡、审批预览、会话授权与验证
- [M4 实现说明](docs/m4-implementation.md) —— 项目文件浏览、路径校验与验证
- [M5 实现说明](docs/m5-implementation.md) —— Skills 管理、编辑、会话注入与验证
- [M6 实现说明](docs/m6-implementation.md) —— 项目信任、Skills 启停/模型可见与验证

## 核心决策

| 决策 | 结论 |
| --- | --- |
| 进程模型 | UI（rpi-rune.exe）与 Agent Host（rpi-rune-host.exe）双进程 |
| 通信 | 本机命名管道 + 帧化 JSON-RPC 2.0；大对象走 Blob |
| Agent | Host 直接嵌入 rpi-harness，不驱动 rpi --mode rpc |
| 会话存储 | 复用 rpi JSONL 与项目 .rpi/sessions；SQLite 只做索引 |
| 扩展 | 运行时只用 rpi 原生 Rust 插件 ABI；不引入 Luau/JS |
| GUI | 只用 Rune；无 Electron/Chromium/WebView |
| 安全 | 项目资源默认不信任；写文件/命令/MCP/插件默认审批 |

## 计划中的结构

```
apps/desktop/     Rune UI
apps/host/        Agent Host
crates/protocol/  线协议
crates/engine/    Host 业务编排
crates/agent/     rpi 适配
crates/mcp/       MCP 客户端
crates/resources/ Skills / Plugins
crates/storage/   SQLite 索引
crates/ui/        设计系统
features/*        项目、会话、时间线、文件、MCP、插件、Skills、设置
```


## 环境要求

- Windows 10/11 x64
- Rust stable（当前验证：1.97.1）
- Rune 源码：运行 `pwsh scripts/fetch-rune.ps1`（约 130 MB，放到仓库同级的 `..\rune-local-build`）
- rpi 源码：默认路径 `..\pi-rust`（见根 `Cargo.toml`；可按需改成绝对路径）

## M6 运行（当前代码）

M6 已支持：真实模型对话、项目/会话、工具与审批、工具卡/Diff、文件浏览、Skills 管理、项目信任与 Skill 状态。

![M6 trust](docs/assets/m6-trust.png)

首次构建前先准备 Rune 源码（不在 crates.io 发布）：

```powershell
pwsh scripts/fetch-rune.ps1
```

### 配置真实模型（可选）

未配置时使用 Faux Provider。配置任意 OpenAI 兼容端点：

1. 准备 agent 目录下的 `models.json`（示例见 [M2 实现说明](docs/m2-implementation.md)）
2. 设置环境变量后启动 Host：

```powershell
$env:RPI_CODING_AGENT_DIR = "C:/path/to/agent-dir"
$env:RPI_RUNE_PROVIDER = "magpie"
$env:RPI_RUNE_MODEL = "group/ds"
$env:RPI_RUNE_THINKING = "low"
```

已验证本地 magpie 端点 `http://127.0.0.1:3425/v1` 与模型 `group/ds`。

### 方式一：自动启动 Host

```powershell
cargo build -p rpi-rune-host
cargo run -p rpi-rune-desktop
```

桌面端会在同目录查找 `rpi-rune-host.exe` 并自动启动。连接后：

1. 点击 `+ project` 选择项目目录
2. 点击 `+ session` 新建会话
3. 在输入框输入 prompt，点击 `Send`
4. 关闭后重新打开，历史会话会从 `.rpi/sessions` 恢复

### 方式二：两个终端（便于看 Host 日志）

```powershell
# 终端 1
cargo run -p rpi-rune-host

# 终端 2
cargo run -p rpi-rune-desktop
```

### 只验证 Host / 协议（无 Rune）

```powershell
cargo run -p rpi-rune-host
cargo run -p rpi-rune-client --example probe
```

### 当前限制

- 只有 Windows 命名管道实现；macOS/Linux 等待后续。
- Host 提供 projects/sessions/approvals；M0 的 `demo.start` 仍保留用于协议探针。
- 未配置模型时回退到 Faux Provider，回复内容固定。
- 审批支持 Allow / Allow for session / Deny；仍无项目/全局持久策略与命令沙箱。
- 工具卡不持久化；文件面板只读且为扁平导航。
- 项目默认 untrusted；trusted 后项目 Skills 才会被发现和注入。
- Skills 支持自定义名称新建、启停与模型可见；尚无重命名/删除/导入导出。
- MCP、插件、Keyring、Git 变更仍在后续阶段。
- 会话标题固定为 “New session”；项目保存在本地 `projects.json`。
- 关闭桌面端后 Host 会等待 30 秒再退出；期间重新打开桌面端可直接复用。
- Windows IPC 尚无 token/ACL；只使用本机命名管道。

## 检查

```powershell
pwsh scripts/check.ps1
```

## 下一步

1. 评审 [需求与设计文档](docs/requirements-design.md)，确认 P0 范围与命名。
2. 完成 M1：项目注册表、会话列表、JSONL 会话、会话内对话（已完成）。
3. 完成 M2：真实 Provider、工具注册、写操作审批（已完成）。
4. 完成 M3：工具卡、审批预览、会话授权（已完成）。
5. 完成 M4：右侧项目文件浏览与预览（已完成）。
6. 完成 M5：Skills 管理与会话注入（已完成）。
7. 完成 M6 第一切片：项目信任与 Skills 状态（已完成）。
8. 继续 M6：MCP stdio、插件管理、Keyring/设置页、Git Diff。
