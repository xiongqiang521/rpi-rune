# RPI Rune 桌面端需求与设计文档

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0.1（草案，待评审） |
| 日期 | 2026-11-29 |
| 产品代号 | **RPI Rune**（暂定，可替换） |
| 目标平台 | Windows 10 22H2+ / Windows 11，x64 优先，arm64 后续 |
| 技术栈 | Rust + Rune（GPU 原生 GUI）+ rpi（Agent Runtime） |
| 参考实现 | opencode-rune（交互、架构与 Windows 集成参考） |
| 代码仓库 | C:\code\rust\rpi-rune |
| 关联仓库 | C:\code\rust\pi-rust（rpi）、Rune（anomalyco/rune） |

> 本文是需求 + 技术设计的合并文档。P0 为 MVP 必须，P1 为首个正式版应有，P2 为后续演进。
> 文中 “必须/应/可以” 分别对应强制、推荐、可选。

---

## 目录

1. 一页纸摘要
2. 背景与问题
3. 目标、成功指标与非目标
4. 术语
5. 用户与核心场景
6. 产品范围与优先级
7. 信息架构与交互设计
8. 功能需求
9. 非功能需求
10. 总体架构
11. MCP 详细设计
12. 插件详细设计
13. Skills 详细设计
14. 安全与隐私
15. 性能与容量
16. 可靠性与可观测性
17. 测试策略
18. 打包、发布与更新
19. 里程碑与排期
20. 验收标准
21. 风险与对策
22. 开放问题
23. 附录

---

## 1. 一页纸摘要

RPI Rune 是一个 **Windows 优先、纯 Rust、本地优先** 的编码智能体桌面工作台：

- **Agent 内核**使用 rpi：复用其 Agent Loop、模型 Provider、工具、JSONL 会话、压缩、Skills、Rust 原生插件 ABI。
- **界面**使用 Rune：GPU 原生渲染，无 Electron、无 Chromium、无 WebView；交互与工程组织参考 opencode-rune。
- **产品结构**：项目管理（目录/文件树）→ 项目下多个会话（并行、可恢复、可分叉）→ MCP / 插件 / Skills 三类资源统一管理。
- **进程架构**：UI 进程（rpi-rune.exe）与 Agent Host 进程（rpi-rune-host.exe）分离，通过本机命名管道 + JSON-RPC 通信；插件、模型网络、工具执行不阻塞 UI，崩溃可恢复。
- **不做什么**：不做云服务、不做 Web/移动端、不做完整 IDE、不引入 Node/TypeScript/Python 作为应用运行时；外部 MCP Server 由用户自行提供，语言不限。

**MVP 交付物**：可安装的 Windows x64 桌面应用，支持打开项目、创建/恢复会话、流式对话、工具审批、文件树、模型配置、MCP（stdio）、Skills 管理、插件安装/信任/启用。Beta 增加 Git 变更、MCP HTTP/OAuth、搜索与导出、自动更新、国际化与无障碍。

---

## 2. 背景与问题

### 2.1 rpi 的现状

rpi 是 Rust 原生的 coding-agent runtime，当前 workspace 版本为 0.33.0（以 Cargo.toml 为准），核心能力包括：

| 层 | 能力 |
| --- | --- |
| rpi-ai | Anthropic Messages、OpenAI Chat Completions / Responses、兼容网关、流式事件、Faux Provider |
| rpi-agent | Agent Loop、工具调用、Steering/Follow-up 队列、取消、Hooks、AgentEvent |
| rpi-harness | Session 树、JSONL 持久化、崩溃恢复、压缩、Skills、Prompt 模板、系统提示组合 |
| rpi-runtime | 模型目录、凭据解析、认证状态、模型/Thinking 选择，可脱离 CLI 嵌入 |
| rpi-tools | read / write / edit / bash / Windows powershell，ExecutionEnv 抽象 |
| rpi-extensions + rpi-plugin-sdk | 稳定 C ABI 的 Rust cdylib 插件、工具/Provider/资源发现、生命周期与租约 |
| rpi-cli | TUI、资源发现、会话构建、插件加载、远程模式；是重要的行为参考，但不是可复用 GUI 库 |

rpi 的 ROADMAP 明确写着 **“Not planned: A visual/GUI application”**。因此桌面端应作为独立产品构建，复用其库能力，而不是等待上游提供 GUI。

### 2.2 Rune 与 opencode-rune 的现状

- Rune 是 Rust 编写的 GPU 原生 UI 框架，自带渲染、文本、布局、动画与平台壳，支持 Windows/macOS/Linux/Web 目标。
- opencode-rune 已证明 “Rust + Rune 构建复杂桌面 Agent 客户端” 的可行性，包含会话时间线、代码与 Diff 视图、设置、MCP 管理、插件宿主、自动更新、Windows 安装器等。
- opencode-rune 的业务模型绑定 OpenCode Server 协议，且其扩展体系包含 Luau 插件；这两点不适合直接照搬到 rpi。

### 2.3 真实缺口

| 缺口 | 现状 | 本产品需要补齐 |
| --- | --- | --- |
| 桌面 GUI | rpi 只有 TUI | Rune 应用壳、设计系统、会话时间线、编辑器/文件树 |
| 项目模型 | rpi 以 cwd + .rpi 为中心 | 项目注册表、最近项目、信任、项目页 |
| 会话管理 | JSONL 文件 + CLI 选择器 | 多会话标签、归档、搜索、分叉、导入导出 |
| MCP | rpi 没有 MCP 客户端 | 独立 mcp crate：stdio / Streamable HTTP / SSE、OAuth、工具桥接 |
| 插件管理 | 有 loader + ABI | 安装、哈希、信任、启用/禁用、ABI 诊断、崩溃归因 |
| Skills 管理 | 有 loader + 系统提示注入 | 可视化列表、编辑、冲突、导入导出、按项目启停 |
| 模型/密钥 | runtime 有解析，CLI 写 auth.json | Windows 凭据管理器、Provider 向导、连接测试 |
| 桌面分发 | CLI 安装脚本 | MSI、签名、自动更新、回滚、单实例、深链、通知 |

---

## 3. 目标、成功指标与非目标

### 3.1 产品目标

1. **一个窗口完成日常编码 Agent 工作流**：打开项目 → 提问 → 看流式回复 → 审批工具 → 查看 Diff → 继续/分叉/恢复。
2. **项目管理优先**：项目是资源、会话、文件、MCP、插件、Skills 的边界；切换项目不丢状态。
3. **本地优先、可审计**：会话、配置、日志默认全部在本机；用户能看见 Agent 读了什么、改了什么、调用了什么。
4. **安全默认**：项目资源默认不信任；写文件/执行命令/MCP/插件工具默认需审批；密钥不进日志、不进会话文件。
5. **纯 Rust 交付**：应用本体不使用 Node/Electron/WebView；只有用户自行配置的外部 MCP Server 可以是任意语言。
6. **崩溃可恢复**：UI 崩溃不影响 Host；Host 崩溃后会话从 JSONL 已提交帧恢复，不丢已落盘消息。

### 3.2 成功指标（Beta 门槛）

| 指标 | 目标 |
| --- | --- |
| 冷启动到首帧 | p50 ≤ 800 ms，p95 ≤ 1.5 s（参考机：i5-12400 / 16 GB / NVMe / Win11） |
| Host 就绪 | p50 ≤ 1.5 s，p95 ≤ 3 s（不含插件懒加载） |
| 首次 token 展示 | 收到 provider 首包后 ≤ 100 ms |
| 流式帧率 | 1k delta/s 下保持 ≥ 55 fps |
| 会话崩溃恢复 | 已提交消息 0 丢失；中断 run 可一键恢复 |
| 审批误操作 | 无 “未审批即写文件/执行命令” 的 P0 缺陷 |
| Beta 崩溃自由会话 | ≥ 99.5%（按 session 统计，不含 provider 网络错误） |
| 用户任务完成率 | 内测用户 5 项核心任务 ≥ 90% 成功率 |

### 3.3 非目标（V1 明确不做）

- 云端同步、账号体系、多人协作、托管推理。
- Web 版、移动端、macOS/Linux 正式支持（架构可移植，但 V1 只验收 Windows）。
- 完整 IDE：不替代 VS Code，不做 LSP、调试器、终端模拟器、完整 Git 客户端。
- 内置浏览器 / 网页预览。
- Rune Luau 插件、JS/TS 插件、Python 插件作为应用扩展机制。
- 自动安装 Node/Python 运行时；MCP 预设如依赖 npx 必须明确提示。
- 多用户、远程桌面共享、企业策略中心（后续可加）。
- 模型托管、代理计费、提示词市场。

---

## 4. 术语

| 术语 | 含义 |
| --- | --- |
| Project | 用户添加的本地目录；拥有独立 .rpi 资源、会话集合、信任状态 |
| Session | 一次可持续的对话/任务；对应一份 rpi JSONL；属于某个 Project |
| Lane | rpi 会话内的执行通道，桌面端默认只用 main |
| Branch / Fork | 从某条消息分叉出的新会话或新分支 |
| Entry | rpi 会话中的持久化记录：消息、模型变更、Thinking 变更、压缩摘要等 |
| Transcript | UI 侧对 Entry + 流式事件折叠后的时间线模型 |
| Tool | Agent 可调用的能力：内置文件/命令工具、MCP 工具、插件工具 |
| Approval | 工具执行前的人工确认；与 “项目信任” 是两件事 |
| MCP Server | 通过 Model Context Protocol 提供工具/资源/提示的外部进程或 HTTP 服务 |
| Plugin | 通过 rpi 稳定 C ABI 加载的 Rust cdylib，可注册工具、Provider、资源等 |
| Skill | 带 YAML frontmatter 的 Markdown 指令包，注入系统提示或手动调用 |
| Host | rpi-rune-host.exe，持有 Agent、Session、MCP、插件与文件访问权 |
| UI | rpi-rune.exe，Rune 渲染进程，只通过 IPC 操作 Host |
| Blob | 大对象存储：工具输出、图片、附件；事件只传引用与预览 |

---

## 5. 用户与核心场景

### 5.1 用户画像

| 画像 | 需求 | 关键痛点 |
| --- | --- | --- |
| Rust 独立开发者 | 在多个 crate/仓库间切换，快速让 Agent 读代码、改代码、跑测试 | CLI 看不到 Diff、审批不直观、会话难管理 |
| 技术负责人 / 评审者 | 观察 Agent 改了什么、为什么改、成本多少 | 缺少可审计的工具调用与变更视图 |
| Agent 高级用户 | 管理大量 MCP Server、插件、Skills，按项目隔离 | 配置文件分散、密钥管理混乱、插件信任不透明 |
| 新手 | 安装即用，配置 Provider，理解 Agent 在做什么 | 终端门槛高、错误信息不友好 |

### 5.2 核心用户旅程

1. **首次启动**：欢迎页 → 选择数据目录（默认 %LOCALAPPDATA%）→ 配置 Provider/API Key → 打开第一个项目 → 信任提示 → 新建会话。
2. **日常修复 Bug**：打开项目 → 会话列表选择上次会话或新建 → @ 引用文件 → 提问 → 审批 edit 的 Diff → 审批 cargo test → 查看结果 → 结束。
3. **接入 MCP**：项目页 → MCP → 添加 stdio Server → 测试连接 → 查看工具 → 在会话中启用 → 调用并审批。
4. **安装插件**：设置 → 插件 → 选择本地 DLL → 查看能力与哈希 → 信任 → 重启项目引擎 → 新会话可用。
5. **管理 Skills**：项目页 → Skills → 新建/导入 → 编辑 Markdown → 校验 → 在新会话中用 /skill:name 测试。
6. **崩溃恢复**：Agent 运行中 Host 崩溃 → UI 显示断线并自动重连 → 会话标记 “已中断” → 一键恢复或查看已提交内容。

---

## 6. 产品范围与优先级

### 6.1 MoSCoW

| 级别 | 范围 |
| --- | --- |
| **Must（P0）** | 项目添加/列表/信任、文件树、会话创建/切换/流式对话/取消、工具审批、Diff 查看、模型配置与 Keyring、MCP stdio、Skills 列表/启停、插件列表/信任/启停、Windows 安装包 |
| **Should（P1）** | MCP Streamable HTTP + OAuth、会话搜索/归档/恢复/导入导出、Git 变更面板、@文件与 /skill、自动标题、全局搜索、自动更新、深浅色/中英文、无障碍基础 |
| **Could（P2）** | 会话分叉树可视化、多窗口、MCP resources/prompts、插件注册表安装、开发者热重载、内嵌终端、Mermaid/LaTeX、macOS/Linux |
| **Won't（V1）** | 云同步、Web/移动、完整 IDE、浏览器、Luau/JS 插件、模型托管 |

### 6.2 版本切片

- **MVP（内部）**：项目 + 会话 + 对话 + 审批 + 文件树 + 模型设置 + MCP stdio + 插件安装/信任/启停 + Skills 列表/创建/编辑/启停。
- **Beta（公开）**：MCP HTTP/OAuth、搜索、导出/导入、Git 变更面板、自动标题、安装器/自动更新、i18n、无障碍。
- **1.0**：性能与稳定性门槛、崩溃归因、策略细化、文档与迁移工具。

---

## 7. 信息架构与交互设计

### 7.1 主窗口

```
┌──────────────────────────────────────────────────────────────────────────────┐
│  RPI Rune      [项目切换 ▾]            [搜索 Ctrl+K]        [—] [□] [×]       │
├────────────────┬───────────────────────────────────────────────┬─────────────┤
│ 项目            │  修复 MCP 握手超时        gpt-5 ▾  high ▾  ⋯ │ 文件         │
│ ● rpi-rune     │                                               │ ▾ crates/    │
│   + 新建会话    │  你：检查 mcp 连接失败的原因                   │   agent/     │
│   ● 修复握手…   │                                               │   mcp/       │
│   ○ 重构工具层  │  Assistant：我先看日志和配置…                  │ ▾ docs/      │
│ ○ opencode     │  ▸ 思考 12s                                    │              │
│                │  ┌─────────────────────────────────────────┐  │ 变更         │
│ 资源            │  │ read  crates/mcp/src/client.rs  128 行  │  │ M client.rs  │
│  MCP        3  │  └─────────────────────────────────────────┘  │ M config.rs  │
│  插件        2  │  ┌─────────────────────────────────────────┐  │              │
│  Skills      6  │  │ 审批：运行 cargo test -p mcp-client     │  │              │
│                │  │ [允许一次] [本会话允许] [总是允许] [拒绝]│  │              │
│                │  └─────────────────────────────────────────┘  │              │
│                │  ┌─────────────────────────────────────────┐  │              │
│                │  │ 输入…  @文件  /skill  /mcp     [发送]    │  │              │
│                │  └─────────────────────────────────────────┘  │              │
├────────────────┴───────────────────────────────────────────────┴─────────────┤
│ ● Host 已连接 · gpt-5 · 12.4k/128k · $0.03 · 2 个排队     v0.1.0 (protocol 1) │
└──────────────────────────────────────────────────────────────────────────────┘
```

布局规则：

- 左侧栏可折叠（Ctrl+B），宽度可拖拽并持久化；小窗口（< 900 px）自动切换为抽屉。
- 中间为多标签会话区；标签可拖动排序、关闭、重新打开；运行中标签显示状态点。
- 右侧为 “文件 / 变更 / 上下文” 三选一面板，可关闭；文件树与变更共享滚动位置。
- 底部状态栏显示 Host 连接、模型、上下文用量、费用、队列、版本。
- 所有破坏性操作（删除会话、移除项目、撤销信任、卸载插件）必须二次确认，并说明影响范围。

### 7.2 首页 / 项目页

**首页**：最近项目卡片（名称、路径、Git 分支、最近会话、资源数量）、打开文件夹、克隆仓库（P2）、导入配置、帮助。

**项目页**：

```
项目：rpi-rune                         C:\code\rust\rpi-rune    [在资源管理器中打开]
──────────────────────────────────────────────────────────────────────────────
Sessions            Resources                 Files
● 修复 MCP 握手      MCP 3 个（2 启用）          src/
○ 重构工具层         Plugins 2 个（1 信任）      docs/
○ 写设计文档         Skills 6 个（4 模型可见）    Cargo.toml
[+ 新建会话]         [管理 MCP] [管理插件] [管理 Skills]
```

- 项目页是资源管理的入口，也是 “新会话” 的默认上下文。
- 顶部显示信任状态：已信任 / 未信任（项目资源未加载），点击可查看/撤销。
- 路径支持复制、在 Explorer 中显示、在外部编辑器中打开。
- 若目录不是 Git 仓库，隐藏 “变更” 面板并提示。

### 7.3 会话页

- 时间线按 Turn 分组：用户消息、Assistant 文本、Thinking（默认折叠）、工具调用、审批卡、错误/重试、压缩、用量。
- 工具卡显示：工具名、目标（文件/命令/服务器）、状态（运行/成功/失败/取消）、耗时、输出预览；大输出可展开/下载。
- Diff 卡：文件路径、+N -M、统一/分屏切换、逐行评论（P2）、打开文件。
- 审批卡固定在时间线底部（不随滚动丢失），支持键盘 A 允许、D 拒绝、Esc 稍后。
- 输入框固定在底部；流式期间可继续输入并选择 “排队 / 打断并发送”（Steering/Follow-up）。
- 会话标题可双击重命名；自动标题可在设置中关闭。
- 标签右键：重命名、固定、归档、分叉、导出、关闭、删除。

### 7.4 资源管理页

三个并列页面，统一交互：

- 左侧列表 + 搜索 + 范围筛选（全局/当前项目）。
- 右侧详情：状态、路径、配置、工具/能力、日志、操作按钮。
- 顶部主操作：添加 / 导入 / 刷新 / 重启引擎。
- 所有 “启用/禁用” 变更默认只影响新会话；提供 “立即重启项目引擎” 按钮并提示正在运行的会话。

### 7.5 设置

采用两栏设置窗口（非全屏）：

| 分组 | 页面 |
| --- | --- |
| 通用 | 语言、启动行为、关闭行为、默认项目目录 |
| 外观 | 主题（系统/浅/深/高对比）、字体、缩放、动画 |
| 模型 | Provider 列表、模型目录、认证状态、默认模型/Thinking、代理 |
| Agent | 压缩阈值、重试、超时、最大并行会话、自动标题 |
| 工具与审批 | 默认审批策略、路径白名单、命令黑名单、已记住的授权 |
| MCP | 全局 Server 管理、日志、OAuth |
| 插件 | 已安装、信任、更新、开发者模式 |
| Skills | 全局 Skills 管理 |
| 快捷键 | 可搜索的快捷键表 |
| 数据与隐私 | 数据目录、导出/导入、清理缓存、日志、崩溃转储、遥测开关 |
| 关于 | 版本矩阵、协议版本、rpi/Rune 版本、开源许可、检查更新 |

### 7.6 快捷键（默认）

| 快捷键 | 行为 |
| --- | --- |
| Ctrl+N | 新建会话 |
| Ctrl+Shift+N | 打开项目 |
| Ctrl+K | 命令面板 |
| Ctrl+P | 快速打开文件 |
| Ctrl+Shift+F | 全局搜索 |
| Ctrl+F | 会话内查找 |
| Ctrl+B | 切换侧栏 |
| Ctrl+W | 关闭当前标签 |
| Ctrl+Tab / Ctrl+Shift+Tab | 切换标签 |
| Enter | 发送 |
| Shift+Enter | 换行 |
| Esc | 停止生成 / 关闭浮层 |
| Ctrl+, | 设置 |
| Ctrl+Shift+P | 工具/审批面板（P1） |

> 快捷键可配置；Windows 使用 Ctrl，macOS 预留 Cmd 映射。

### 7.7 页面路由（UI 内部）

| 路由键 | 页面 | 说明 |
| --- | --- | --- |
| home | 首页 | 最近项目、打开项目、帮助 |
| project | 项目页 | 概览、会话、资源入口 |
| project.sessions | 会话列表 | 搜索/归档/批量操作 |
| project.files | 文件 | 文件树 + 预览 |
| project.changes | 变更 | Git 状态 + Diff（P1） |
| project.mcp | MCP | 项目级 Server 管理 |
| project.plugins | 插件 | 项目级插件信任/启停 |
| project.skills | Skills | 项目级 Skills 管理 |
| session | 会话页 | 时间线 + 输入框 + 右侧面板 |
| settings | 设置 | 分组页面，支持深链 |
| diagnostics | 诊断 | 版本矩阵、日志、崩溃、MCP/插件状态 |

- 路由状态由 UI 持有并持久化（上次打开的项目/会话/标签）。
- 深链映射：rpirune://project/<id>/session/<id> → 打开项目并定位会话；找不到时回退首页并提示。
- 路由切换不阻塞：先渲染骨架，再向 Host 请求数据；加载失败显示可重试错误页。

---

## 8. 功能需求

### 8.1 项目管理

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| PRJ-01 | P0 | 通过系统文件夹选择器添加项目；保存规范化绝对路径 | 同一路径大小写/分隔符不同不得重复添加 |
| PRJ-02 | P0 | 项目列表显示名称、路径、最近打开、Git 分支、信任状态、资源计数 | 重启后保持 |
| PRJ-03 | P0 | 支持重命名显示名、固定、排序、从列表移除（不删除磁盘文件） | 移除后会话文件保留 |
| PRJ-04 | P0 | 打开项目时检测 .rpi 资源；未信任则显示信任对话框，列出将加载的 Skills/插件/MCP/系统提示文件 | 未信任时绝不加载项目原生插件与项目 MCP |
| PRJ-05 | P0 | 信任决定写入兼容 rpi 的 trust.json；支持撤销信任 | 撤销后新会话不加载项目资源 |
| PRJ-06 | P0 | 文件树懒加载，遵循 .gitignore/.ignore，隐藏文件可切换 | 50k 文件仓库展开不卡顿 |
| PRJ-07 | P1 | 文件树右键：打开、在 Explorer 显示、复制路径、复制相对路径、添加到对话、新建/重命名/删除（确认） | 删除走回收站或二次确认 |
| PRJ-08 | P0 | 文件预览：文本（行号/换行）、Markdown、图片；二进制显示元信息 | 大文件截断并提示 |
| PRJ-09 | P0 | 监听项目文件变化，刷新文件树与 Git 变更 | 外部编辑后 1s 内更新 |
| PRJ-10 | P1 | Git 变更面板：staged/unstaged/untracked、Diff、打开文件 | 非 Git 项目隐藏 |
| PRJ-11 | P1 | 项目级设置：默认模型、审批策略、MCP/Skills 启停 | 存储在 app DB，不污染项目配置 |
| PRJ-12 | P2 | 项目模板/克隆、工作树切换 | 后续 |
| PRJ-13 | P0 | 检测会话目录被外部 CLI 占用/写入；显示 “外部会话” 并刷新 | 不破坏 rpi 文件锁语义 |
| PRJ-14 | P1 | 提示 .rpi/ 是否加入 .gitignore；不自动修改 | 用户可一键添加 |

**数据边界**：项目的会话默认存放在 <project>/.rpi/sessions（与 rpi CLI 一致）；若 .rpi/settings.json 设置了 sessionDir，必须遵循。应用不得把会话搬到自己的私有目录，否则 CLI 互操作会断。

### 8.2 会话

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| SES-01 | P0 | 在项目下新建会话，继承项目默认模型/Thinking/工具 | 新会话立即出现在列表 |
| SES-02 | P0 | 会话列表：标题、更新时间、状态、模型、父会话；支持搜索、固定、归档 | 1000 会话列表流畅 |
| SES-03 | P0 | 打开多个会话为标签；支持切换、关闭、重新打开、恢复上次标签 | 重启后恢复 |
| SES-04 | P0 | 流式显示文本、Thinking、工具调用、用量、错误 | 首 token 及时、顺序正确 |
| SES-05 | P0 | 发送、Steering（运行中插入）、Follow-up（结束后追加）、取消 | 取消 500ms 内 UI 响应 |
| SES-06 | P0 | 会话 JSONL 持久化；崩溃后从最后提交帧恢复 | 与 rpi 格式兼容 |
| SES-07 | P0 | 运行中 Host 崩溃后，会话标记 “已中断”；支持恢复/放弃 | 不自动产生费用 |
| SES-08 | P0 | 重命名、删除（回收站式）、恢复 | 删除可撤销 30 天 |
| SES-09 | P1 | 从任意助手/用户消息分叉新会话 | 父会话不变 |
| SES-10 | P1 | 导出 Markdown / 原始 JSONL；导入会话到项目 | 导入冲突需确认 |
| SES-11 | P1 | 手动压缩上下文；显示自动压缩事件与前后 token | 历史不被删除 |
| SES-12 | P1 | 会话内搜索与跳转到消息 | 高亮、上一个/下一个 |
| SES-13 | P1 | 自动标题（本地规则优先，可选模型生成） | 可关闭；不泄露到日志 |
| SES-14 | P1 | 附件：图片、文本文件、拖拽、粘贴；@ 文件引用 | 大小限制、类型校验 |
| SES-15 | P0 | 每会话可切换模型/Thinking/工具集，变更写入会话 | 运行中切换需确认 |
| SES-16 | P2 | 会话树/分支可视化、消息回退/重做 | 后续 |
| SES-17 | P0 | 会话统计：token、缓存命中、费用、耗时 | 与 rpi usage 对齐 |

**会话状态机**：

```
Created → Opening → Idle ──prompt──→ Running ──tool──→ WaitingApproval
                      ↑                  │                  │
                      │                  ├──compact──→ Compacting
                      │                  ├──retry────→ Retrying
                      │                  └──abort────→ Aborting → Idle
                      └────────────────── Error / Interrupted
```

- Interrupted：Host 崩溃或进程被杀；只有用户确认后才恢复运行，避免静默扣费。
- 同一会话同一时刻只允许一个 run；Steering 进入队列，由 Agent Loop 在检查点消费。
- 会话写锁由 rpi SessionStorage 的 writer lease 保证；外部 CLI 占用时，GUI 只能只读打开。

### 8.3 对话、工具与审批

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| CHAT-01 | P0 | Markdown 渲染：标题、列表、表格、引用、链接、行内代码、代码块高亮 | 代码块可复制、换行、超长折叠 |
| CHAT-02 | P0 | Thinking 折叠显示，显示耗时；可设置默认展开 | 不打断流式布局 |
| CHAT-03 | P0 | 工具卡：read/write/edit/bash/powershell/MCP/插件统一卡片 | 失败显示 stderr/错误原因 |
| CHAT-04 | P0 | edit 审批显示文件路径与 Diff；write 显示新文件预览；bash 显示命令与 cwd | 拒绝后文件不变 |
| CHAT-05 | P0 | 审批选项：允许一次、本会话允许、本项目始终允许、全局始终允许、拒绝并填写原因 | 记住的授权可在设置撤销 |
| CHAT-06 | P0 | 审批超时（默认 5 分钟）自动拒绝；会话可配置 | UI 显示倒计时 |
| CHAT-07 | P0 | 路径守卫：文件工具目标必须在项目根内；越界需显式授权 | 阻断 ..、UNC 设备路径、ADS、符号链接逃逸 |
| CHAT-08 | P0 | 工具输出截断与完整 Blob；可展开/下载 | 不把 10MB 输出塞进 IPC |
| CHAT-09 | P0 | 运行中取消工具/整轮；工具支持取消令牌 | 子进程树被清理 |
| CHAT-10 | P1 | 错误卡：认证、限流、上下文超限、网络、模型不存在，提供修复动作 | 一键跳转设置/重试/压缩 |
| CHAT-11 | P1 | @ 文件/目录/会话引用；/skill:name；斜杠命令面板 | 搜索结果键盘可达 |
| CHAT-12 | P1 | 通知：后台完成、失败、等待审批时发 Windows Toast；点击聚焦 | 不对每个 token 通知 |
| CHAT-13 | P2 | 工具输出内联图片、Mermaid、LaTeX | 后续 |
| CHAT-14 | P1 | 变更审阅：按轮次查看 Agent 改动的文件与 Diff | 与 Git 工作区一致 |

**默认审批策略**：

| 工具 | 默认 | 可配置 |
| --- | --- | --- |
| read | 自动 | 是 |
| write / edit | 询问（Diff） | 是，可按项目 |
| bash / powershell | 询问（命令） | 是，可加命令黑名单 |
| MCP 工具 | 询问 | 可按 Server/工具 |
| 插件工具 | 询问 | 可按插件；只读注解不作为信任依据 |
| 未知工具 | 拒绝并提示 | 是 |

**审批数据流**：

```
Agent Loop → before_tool_call hook → ApprovalBroker
   → 发送 approval.requested 到 UI
   → 用户允许/拒绝/修改参数（P1）
   → oneshot 回传 hook
   → 允许：工具执行；拒绝：返回结构化错误给模型
```

- “始终允许” 绑定 工具名 + 参数指纹/项目；MCP/插件工具 schema 或哈希变化后自动失效。
- 审批是安全边界，不是沙箱。bash 仍以当前用户权限运行；文档必须明确这一点。

### 8.4 MCP 管理

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| MCP-01 | P0 | 全局与项目两级 Server 列表；显示状态、传输、工具数、最后错误 | 项目 Server 受信任门控 |
| MCP-02 | P0 | 添加/编辑/删除 stdio Server：命令、参数、cwd、环境变量、超时、自动启动 | 命令预览；不自动执行 |
| MCP-03 | P1 | 添加/编辑 Streamable HTTP Server：URL、Headers、超时 | URL 校验、仅 HTTPS（localhost 例外） |
| MCP-04 | P1 | 兼容旧版 SSE 传输 | 明确标记 legacy |
| MCP-05 | P0 | “测试连接”：initialize、tools/list、显示服务器信息与工具 schema | 失败显示协议/进程/认证原因 |
| MCP-06 | P0 | 按会话/项目启用或禁用 Server 与单个工具 | 新会话生效；运行中变更需确认 |
| MCP-07 | P0 | MCP 工具调用审批、超时、取消、输出大小限制 | 取消能终止请求 |
| MCP-08 | P0 | Server 崩溃自动重启（指数退避）；Host 不崩 | 状态与日志可见 |
| MCP-09 | P0 | 日志：stdout/stderr、协议帧摘要、错误；脱敏 | 最近 2000 行/5MB 环形缓冲 |
| MCP-10 | P1 | OAuth 2.1 + PKCE：浏览器授权、loopback 回调、刷新、登出 | Token 只进 Keyring |
| MCP-11 | P1 | 导入/导出 mcpServers 兼容 JSON；从剪贴板粘贴 | 导入前预览与校验 |
| MCP-12 | P1 | 工具名冲突/覆盖检测；命名空间隔离 | 不静默覆盖内置工具 |
| MCP-13 | P2 | MCP Resources / Prompts 列表与读取 | 作为上下文附件 |
| MCP-14 | P2 | Roots / Sampling / Elicitation | 需协议与安全评审 |

### 8.5 插件管理

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| PLG-01 | P0 | 列出全局/项目插件：名称、版本、ABI、路径、哈希、状态、能力 | 加载失败显示原因 |
| PLG-02 | P0 | 从本地 .dll 或目录安装；校验 PE x64 架构、哈希、ABI | 复制到应用插件库，不直接引用源路径 |
| PLG-03 | P0 | 首次加载前显示信任对话框：路径、哈希、签名者、能力、风险说明 | 未信任绝不 LoadLibrary |
| PLG-04 | P0 | 按项目启用/禁用；默认只影响新会话 | 提供 “重启项目引擎” |
| PLG-05 | P0 | ABI 不兼容/加载失败/初始化 panic 时，Host 存活并展示诊断 | 连续崩溃进入安全模式 |
| PLG-06 | P0 | 显示插件注册的工具、Provider、资源发现、命令；可查看 schema | UI 面板类扩展不支持需明示 |
| PLG-07 | P1 | 更新/卸载：版本目录原子替换、保留回滚 | 运行中不允许覆盖 |
| PLG-08 | P1 | 项目内插件默认不信任；信任绑定哈希 | 文件变化后重新确认 |
| PLG-09 | P2 | 从 rpi 扩展注册表安装预编译包（哈希/签名校验） | 复用 rpi-extension.json 约定 |
| PLG-10 | P2 | 开发者模式：监听重建、热重载 | 仅开发构建 |
| PLG-11 | P0 | 明确 “原生代码 = 完整用户权限”，不宣称沙箱 | 文档与 UI 一致 |

### 8.6 Skills 管理

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| SKL-01 | P0 | 列出全局/项目 Skills：名称、描述、范围、路径、状态、是否模型可见 | 解析失败显示诊断 |
| SKL-02 | P0 | 新建/编辑 SKILL.md：frontmatter 表单 + Markdown 正文 + 实时校验 | 名称/描述长度、YAML 合法 |
| SKL-03 | P0 | 导入目录/ZIP；导出；同名冲突处理 | 拒绝符号链接/路径穿越 |
| SKL-04 | P0 | 按项目/全局启用、禁用、模型可见开关 | 不修改原文件也可覆盖（App DB） |
| SKL-05 | P1 | 冲突展示：项目覆盖全局；可查看被遮蔽版本 | 与 rpi project-wins 一致 |
| SKL-06 | P1 | 预览最终系统提示中的 Skill 列表；在新会话中测试 | 展示来源与转义 |
| SKL-07 | P1 | 文件监听：外部编辑后自动刷新 | 不覆盖未保存编辑 |
| SKL-08 | P1 | 项目 Skills 受信任门控 | 未信任不注入 |
| SKL-09 | P2 | Skill 使用统计、推荐、模板市场 | 后续 |

### 8.7 模型与 Provider

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| MOD-01 | P0 | 读取并展示 rpi 模型目录：Provider、模型、上下文、能力、认证状态 | 与 models.json 一致 |
| MOD-02 | P0 | 添加/编辑自定义 Provider：API 类型、Base URL、模型列表、Headers | 写入兼容 models.json，保留未知字段 |
| MOD-03 | P0 | API Key 存入 Windows Credential Manager；UI 只显示 “已配置” | 不写明文、不回显 |
| MOD-04 | P0 | 测试连接：认证 + 最小请求；区分 401/429/网络/模型不存在 | 不泄露 Key |
| MOD-05 | P0 | 默认模型/Thinking；会话级覆盖 | 非推理模型自动钳制 Thinking |
| MOD-06 | P0 | 支持环境变量 Key（如 ANTHROPIC_API_KEY）并显示来源 | 不复制到 app 配置 |
| MOD-07 | P1 | 导入现有 ~/.rpi/agent/auth.json（可选、提示明文风险） | 迁移后建议删除明文 |
| MOD-08 | P1 | 代理设置：系统/环境变量/自定义；测试 | 不影响 MCP 本地连接 |
| MOD-09 | P1 | 费用/用量展示，按会话与项目聚合 | 数据来自 rpi usage |

### 8.8 搜索

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| SRCH-01 | P1 | 会话搜索：标题 + 消息正文；按项目/全局 | 10k 会话 ≤ 300ms |
| SRCH-02 | P1 | 文件快速打开：模糊路径 | 键盘操作 |
| SRCH-03 | P1 | 文件内容搜索：ripgrep 语义、忽略规则、上限 | 结果可跳转行 |
| SRCH-04 | P1 | 命令面板：动作、项目、会话、设置项 | 最近使用优先 |
| SRCH-05 | P1 | 会话内查找：高亮、上下跳转 | 流式期间可用 |

### 8.9 Windows 集成

| ID | 优先级 | 需求 | 验收要点 |
| --- | --- | --- | --- |
| WIN-01 | P0 | 单实例；第二次启动把项目/会话深链转交现有窗口 | 不启动重复 Host |
| WIN-02 | P0 | 深链：rpirune://project/<id>/session/<id> | 冷启动/热启动均可用 |
| WIN-03 | P0 | 系统通知：完成/失败/等待审批；点击聚焦 | 尊重勿扰模式 |
| WIN-04 | P1 | 任务栏进度与徽标；跳转列表（最近项目/新建会话） | 状态准确 |
| WIN-05 | P0 | 高 DPI（100%–200%）、深色模式、IME、中文输入 | 无模糊/错位 |
| WIN-06 | P1 | 文件拖入窗口、图片粘贴、Explorer “打开方式”（P2） | 路径正确 |
| WIN-07 | P0 | 长路径（>260）、UNC 路径、大小写不敏感比较 | 不截断 |
| WIN-08 | P0 | 崩溃转储与 “安全模式” 启动 | 可导出诊断包 |
| WIN-09 | P1 | 开机自启（可选）、关闭到托盘、后台运行 Host | 可完全退出 |
| WIN-10 | P2 | Windows Hello 解锁、企业策略 | 后续 |

---

## 9. 非功能需求

| 类别 | 要求 |
| --- | --- |
| **语言/依赖** | 应用代码 100% Rust；不引入 Node/Electron/WebView；外部 MCP Server 与用户工具不受此限制 |
| **平台** | Windows 10 22H2+ / Windows 11 x64；arm64 在 P1 评估；macOS/Linux 代码可编译但不验收 |
| **性能** | 见第 15 节；启动、内存、帧率、会话切换、搜索均有量化门槛 |
| **可靠性** | 已提交消息不丢；Host 崩溃可重连；更新失败可回滚；单实例 |
| **安全** | 项目信任、工具审批、Keyring、IPC 鉴权、插件哈希信任、日志脱敏；默认最小权限 |
| **隐私** | 本地优先；遥测默认关闭；导出/删除全部数据；不把会话上传 |
| **可访问性** | 键盘全流程、UIA 屏幕阅读器、高对比、减少动画、200% 缩放、焦点可见 |
| **国际化** | 简体中文 + 英文；所有 UI 字符串外部化；CJK 字体回退；日期/数字本地化 |
| **可维护性** | crate 分层、#![forbid(unsafe_code)] 默认、unsafe 仅平台/插件边界并审计 |
| **可观测性** | 结构化日志、会话 ID、错误码、诊断包、性能标记；不记录 Prompt 明文 |
| **兼容性** | 与 rpi CLI 共用 ~/.rpi/agent、项目 .rpi、JSONL v4、插件 ABI v4 |
| **构建** | 锁文件、固定工具链、可复现构建、CI 在 Windows runner 全量检查 |
| **许可证** | 依赖审计；Rune 许可证以仓库 LICENSE 为准（公开资料存在 MIT/Apache-2.0 两种说法，立项前法务确认） |

---

## 10. 总体架构

### 10.1 架构决策摘要

| ADR | 决策 | 理由 |
| --- | --- | --- |
| ADR-001 | **UI 与 Host 双进程** | 插件是原生代码、模型网络与工具执行可能崩溃/阻塞；UI 必须独立存活；未来可复用到 Web/远程 |
| ADR-002 | **本机命名管道 + JSON-RPC 2.0** | 不开 TCP 端口、天然用户隔离、易调试；Windows 命名管道 ACL 可控 |
| ADR-003 | **Host 直接嵌入 rpi-harness**，不驱动 rpi --mode rpc 子进程 | 需要项目/资源/插件/MCP/会话树等完整能力；--server 模式是单会话子进程且能力有限 |
| ADR-004 | **rpi JSONL 是会话事实源**，SQLite 只做索引/UI 状态 | 与 CLI 互操作；索引可重建；避免双写不一致 |
| ADR-005 | **MCP 用独立 crate + rmcp 适配层** | 官方 Rust SDK 覆盖传输/协议；适配层隔离版本变化，保留自研 fallback |
| ADR-006 | **运行时扩展只用 rpi 原生插件 ABI** | 满足 Rust-only；不引入 Luau/JS；复用现有 ABI 与生命周期 |
| ADR-007 | **单窗口 V1**，架构预留多窗口 | 降低状态同步复杂度；Host 本身支持多客户端 |
| ADR-008 | **大对象走 Blob 引用** | 避免 10MB 工具输出阻塞管道/复制内存；UI 按需读取 |

### 10.2 进程与模块

```mermaid
flowchart LR
  subgraph UI["rpi-rune.exe（Rune UI 进程）"]
    V["View / El"] --> S["App State (Tracked)"]
    S --> C["EngineClient（同步 IPC 客户端）"]
  end

  subgraph HOST["rpi-rune-host.exe（Agent Host）"]
    R["IPC Router"] --> E["Engine"]
    E --> PS["Project / Session Manager"]
    E --> AH["AgentHarness 运行时"]
    E --> MCP["MCP Manager"]
    E --> PLG["Plugin Manager"]
    E --> SKL["Skill Manager"]
    E --> ST["SQLite 索引 / 设置"]
    AH --> RPI["rpi-agent / rpi-harness / rpi-tools"]
    AH --> PRV["rpi-runtime / Providers"]
  end

  C <-->|"命名管道 · JSON-RPC · 帧"| R
  PRV --> API[("模型 API")]
  MCP --> MS[("MCP Servers")]
  PLG --> DLL[("cdylib 插件")]
  AH --> FS[("项目文件 / JSONL 会话")]
```

**为什么不是单进程**：

- 原生插件加载即执行任意代码，单进程崩溃会带走 UI。
- Rune 的 UI 线程必须保持 60/120fps；Agent 的同步文件 I/O、MCP 子进程、模型重试不应共享事件循环。
- UI 与 Host 依赖集不同：UI 不需要 rpi/tokio/reqwest，Host 不需要 Rune/wgpu，两个二进制更小、构建更快。
- Host 可独立重启/升级，会话不中断（UI 重连即可）。

**代价与缓解**：IPC 序列化成本、双进程生命周期、版本握手。通过事件合并、Blob 引用、二进制帧（P2）、同一 workspace 共享协议类型来降低。

### 10.3 工作区与 crate 分层

```
rpi-rune/
├─ apps/
│  ├─ desktop/                 # rpi-rune.exe：Rune AppSpec、壳、路由、主题
│  └─ host/                    # rpi-rune-host.exe：tokio runtime、IPC server
├─ crates/
│  ├─ protocol/                # 线协议 DTO、方法名、错误码、版本；无 rpi/rune 依赖
│  ├─ client/                  # UI 侧同步客户端：管道、重连、请求 future/回调
│  ├─ engine/                  # Host 业务编排：项目、会话、资源、审批、导出
│  ├─ agent/                   # rpi 适配：Session 构建、事件投影、模型切换
│  ├─ mcp/                     # MCP 客户端、传输、工具桥、OAuth
│  ├─ resources/               # Skills / Plugins 发现、校验、信任、文件监听
│  ├─ storage/                 # SQLite（WAL）、迁移、FTS、Blob 元数据
│  ├─ platform/                # 路径、单实例、管道 ACL、Keyring、通知、更新器
│  ├─ ui/                      # 设计系统：颜色、字体、图标、按钮、弹窗、Diff、Markdown
│  ├─ kernel/                  # 轻量 Slots / Overlay / Command / Scheduler
│  └─ testkit/                 # Faux Provider 脚本、Mock MCP、插件 fixture
├─ features/                   # 与 apps 解耦的功能 crate（见下）
│  ├─ projects/  sessions/  timeline/  composer/  files/
│  ├─ mcp/       plugins/   skills/    settings/  search/
├─ docs/
├─ packaging/windows/          # WiX/MSI、签名、更新清单
└─ scripts/                    # 构建、快照、诊断、发布
```

依赖规则（CI 强制）：

1. protocol 不依赖 rpi-*、rune、tokio。
2. agent/mcp/resources/storage 不依赖 rune 或 UI crate。
3. features/* 只依赖 protocol、ui、kernel，**功能之间不得互相依赖**。
4. apps/desktop 只依赖 client、protocol、features/*、ui、kernel。
5. apps/host 只依赖 engine、protocol、storage、platform。
6. 除 platform 的 Windows FFI 与 rpi-plugin-sdk 边界外，crate 默认 #![forbid(unsafe_code)]。

features/* 统一形态（参考 opencode-rune 的 Tier 2 思路）：

```rust
pub struct State { /* 功能私有状态 */ }

pub enum Msg { /* 用户/引擎事件 */ }

pub fn update(state: &mut State, msg: Msg, app: &mut App, tx: &mut rune::Tx) { }

pub fn view(state: &State, app: &App, p: &Palette) -> rune::El { }
```

### 10.4 会话运行时（Host 内部）

每个打开的会话对应一个 SessionActor：

```
SessionActor
├─ Arc<AgentHarness>          # rpi-harness 会话门面
├─ Arc<dyn AgentLane>         # main lane：prompt/steer/abort/set_model/compact
├─ SessionEmitter             # AgentEvent → 内部事件通道
├─ ApprovalBroker             # before_tool_call 挂起等待 UI
├─ EventNormalizer            # AgentEvent → protocol SessionEvent
├─ BlobSink                   # 大输出落盘
└─ SessionIndex               # 标题/统计/状态
```

**串行化原则**：所有会改变 Harness 状态的操作（prompt、abort、set_model、compact、fork、close）进入 mpsc 队列，由 actor 顺序处理；只读查询（历史分页、统计）可并发。工具调用本身由 rpi 并发执行，审批在 hook 内等待，不阻塞 actor 的其他控制命令。

**打开/恢复流程**：

1. 校验项目、信任状态与资源开关。
2. 通过 JsonlSessionRepo 定位/创建 JSONL；获取 writer lease。失败则只读打开并提示。
3. 读取元数据与首屏 Entry（分支叶子、最近 N 条）。
4. 构建 ExecutionEnv（项目 cwd）、内置工具、MCP 工具、插件工具、Skills。
5. 组装系统提示（基础提示 + 项目指令 + Skills 列表），设置 before_tool_call。
6. AgentHarness::create(AgentHarnessOptions { allow_existing_session: true, .. })。
7. 启动事件泵；若存在 pending_resume，向 UI 询问是否恢复。
8. 返回 SessionSnapshot（状态、叶子、首屏、统计、能力）。

**为什么直接嵌入而不是 rpi --server**：现有远程模式每个 start_session 派生一个 rpi --mode rpc 子进程，命令集不含会话树/分叉/资源管理，也不管理项目/MCP/插件；适合远程 TUI，不适合作为桌面后端。我们复用其协议设计经验，但 Host 自己持有 Harness。

### 10.5 事件与 Transcript

rpi 的 AgentEvent 是底层事件；Host 必须归一化为稳定的 UI 事件，避免把 rpi 内部类型直接暴露给 UI：

| rpi 事件 | 归一化事件 | UI 行为 |
| --- | --- | --- |
| AgentStart | run.started | 状态 Running，清空 “重试” 卡 |
| MessageStart | message.started | 插入消息占位 |
| MessageUpdate | message.delta（text/thinking/toolcall） | 增量追加；按 16ms 合并 |
| ToolExecutionStart | tool.started | 插入工具卡 |
| ToolExecutionUpdate | tool.updated | 更新输出预览 |
| ToolExecutionEnd | tool.completed | 状态、耗时、完整输出引用 |
| MessageEnd | message.completed | 用权威快照替换增量 |
| TurnEnd | turn.completed | 结算队列、刷新用量 |
| AgentEnd | run.completed | 状态 Idle、刷新标题/统计 |
| RetryScheduled | run.retrying | 显示重试倒计时 |
| Harness RunStart/RunEnd | run.* | 与 Agent 事件去重 |
| CompactionProgress | compaction.* | 显示压缩中/完成 |

**增量合并**：Host 每 16ms 每会话最多发一帧，message.delta 只含 messageId、contentIndex、kind、text；结构边界（start/end）立即发送。客户端按 seq 排序；发现缺口时请求 session.snapshot 重新对齐。

**消息权威性**：message.completed 携带完整消息（或 Blob 引用）；UI 用它覆盖本地累积，避免 provider 增量/重试导致重复。

### 10.6 IPC 协议

#### 传输与帧

- Windows：命名管道 \\.\pipe\rpi-rune-{user_sid_hash}。
- macOS/Linux（未来）：Unix Domain Socket。
- 帧：u32 little-endian length + UTF-8 JSON；最大 8 MiB/帧。超过阈值的负载必须走 Blob。
- 握手：连接后 5 秒内发送 system.hello，携带协议版本、客户端版本、token。
- 心跳：每 10s system.ping；30s 无响应断开。
- 背压：Host 每客户端有界发送队列；溢出时丢弃增量并置 resyncRequired=true，UI 拉快照。

#### 握手示例

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "system.hello",
  "params": {
    "protocol": "1.0",
    "client": { "name": "rpi-rune", "version": "0.1.0" },
    "token": "base64url-32-bytes"
  }
}
```

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "host": { "version": "0.1.0", "pid": 12345, "startedAt": 1790000000000 },
    "protocol": { "major": 1, "minor": 0 },
    "capabilities": ["projects", "sessions", "mcp", "plugins", "skills", "blobs"],
    "rpi": { "version": "0.33.0", "abi": 4 },
    "platform": "windows-x64"
  }
}
```

#### 事件示例

```json
{
  "jsonrpc": "2.0",
  "method": "session.event",
  "params": {
    "sessionId": "0193f...",
    "seq": 42,
    "event": {
      "type": "message.delta",
      "messageId": "0193f...:assistant:1",
      "channel": "text",
      "index": 0,
      "text": "我先检查 "
    }
  }
}
```

#### 方法分组（完整表见附录 D）

| 分组 | 方法 |
| --- | --- |
| 系统 | system.hello / ping / status / shutdown / diagnostics |
| 项目 | projects.list / add / update / remove / trust / validate / reveal |
| 会话 | sessions.list / create / open / close / send / steer / abort / fork / rename / delete / restore / export / import / history / snapshot |
| 审批 | approvals.pending / approvals.resolve |
| 模型 | models.catalog / models.auth / models.setKey / models.test / sessions.setModel |
| MCP | mcp.list / upsert / remove / enable / test / tools / restart / logs / oauth.start / oauth.logout |
| 插件 | plugins.list / install / remove / enable / trust / restart / diagnostics |
| Skills | skills.list / read / write / create / import / export / delete / enable / validate |
| 文件 | files.list / read / search / watch / reveal / openExternal |
| Git | git.status / git.diff / git.branches |
| Blob | blobs.read / blobs.stat / blobs.gc |

#### 错误码

| 码 | 含义 |
| --- | --- |
| -32700 | JSON 解析失败 |
| -32600 | 请求非法 |
| -32601 | 方法不存在 |
| -32602 | 参数非法 |
| -32000 | 引擎未分类错误 |
| -32001 | 鉴权失败 |
| -32002 | 协议版本不兼容 |
| -32003 | 资源忙（会话被占用） |
| -32004 | 未找到（项目/会话/资源） |
| -32005 | 冲突（重名/状态不允许） |
| -32006 | 已取消 |
| -32007 | 审批拒绝 |
| -32008 | 插件/MCP 初始化失败 |
| -32009 | 数据损坏（JSONL/DB） |

### 10.7 本地数据与路径

| 数据 | 路径 | 说明 |
| --- | --- | --- |
| 全局 rpi 资源 | ~/.rpi/agent/ | models.json、trust.json、skills/、extensions/、mcp.json（新增） |
| 项目资源 | <project>/.rpi/ | settings.json、skills/、extensions/、mcp.json、sessions/ |
| 会话 | <project>/.rpi/sessions/--<encoded-cwd>--/*.jsonl | 与 rpi 一致；不搬迁 |
| App 状态 | %LOCALAPPDATA%\rpi-rune\ | state.db、settings.json、host.json、logs/、blobs/、trash/、updates/ |
| 凭据 | Windows Credential Manager | rpi-rune/provider/<id>、rpi-rune/mcp/<server>/<key> |
| 崩溃转储 | %LOCALAPPDATA%\rpi-rune\crashes\ | 需用户同意才上传 |

支持 --portable（数据放安装目录旁）与 RPI_RUNE_DATA_DIR 覆盖，便于测试/企业部署。

### 10.8 数据模型（SQLite）

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  path TEXT NOT NULL COLLATE NOCASE UNIQUE,
  name TEXT NOT NULL,
  color TEXT,
  pinned INTEGER NOT NULL DEFAULT 0,
  trusted INTEGER NOT NULL DEFAULT 0,
  last_opened_at INTEGER,
  created_at INTEGER NOT NULL
);

CREATE TABLE session_index (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  parent_session_id TEXT,
  title TEXT,
  model TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  message_count INTEGER NOT NULL DEFAULT 0,
  total_tokens INTEGER NOT NULL DEFAULT 0,
  cost_total REAL NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'idle',
  pinned INTEGER NOT NULL DEFAULT 0,
  archived INTEGER NOT NULL DEFAULT 0,
  last_opened_at INTEGER
);
CREATE INDEX session_index_project ON session_index(project_id, updated_at DESC);

CREATE TABLE mcp_servers (
  id TEXT PRIMARY KEY,
  scope TEXT NOT NULL,            -- global | project
  project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  transport TEXT NOT NULL,        -- stdio | http | sse
  config_json TEXT NOT NULL,      -- 不含明文密钥
  enabled INTEGER NOT NULL DEFAULT 1,
  trusted INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'stopped',
  last_error TEXT,
  updated_at INTEGER NOT NULL
);

CREATE TABLE plugins (
  id TEXT PRIMARY KEY,
  scope TEXT NOT NULL,
  project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  version TEXT,
  abi INTEGER,
  path TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 0,
  trusted INTEGER NOT NULL DEFAULT 0,
  capabilities_json TEXT,
  last_error TEXT,
  updated_at INTEGER NOT NULL
);

CREATE TABLE approvals (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  tool TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  decision TEXT NOT NULL,         -- allow | deny
  scope TEXT NOT NULL,            -- session | project | global
  created_at INTEGER NOT NULL,
  expires_at INTEGER
);

CREATE TABLE skills_override (
  path TEXT PRIMARY KEY,
  project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
  enabled INTEGER NOT NULL DEFAULT 1,
  model_visible INTEGER NOT NULL DEFAULT 1,
  updated_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE session_fts USING fts5(
  session_id UNINDEXED, title, body, tokenize='unicode61'
);

CREATE TABLE blobs (
  hash TEXT PRIMARY KEY,
  len INTEGER NOT NULL,
  mime TEXT,
  created_at INTEGER NOT NULL,
  last_access_at INTEGER NOT NULL
);
```

约束：

- session_index、session_fts 均为可重建索引；删除数据库后，Host 可从 JSONL 重建。
- 会话标题优先使用 rpi getName；无名称时用索引标题。
- 项目信任同时写 ~/.rpi/agent/trust.json，保持 CLI 一致。

### 10.9 工具审批与安全边界

**审批 hook 伪代码**：

```rust
let broker = Arc::clone(&approval_broker);

let hook: rpi_agent::BeforeToolCall = Arc::new(move |ctx, signal| {
    let broker = Arc::clone(&broker);
    let tool = ctx.tool_call.name.clone();
    let args = ctx.args.clone();
    Box::pin(async move {
        if !broker.needs_approval(&tool, &args) {
            return None; // 自动放行
        }
        match broker.request(tool, args, signal).await {
            Decision::Allow => None,
            Decision::Deny(reason) => Some(rpi_agent::BeforeToolCallResult {
                block: true,
                reason: Some(reason),
                terminate: false,
                args: None,
            }),
            Decision::AllowWithArgs(edited) => Some(rpi_agent::BeforeToolCallResult {
                block: false,
                reason: None,
                terminate: false,
                args: Some(edited),
            }),
        }
    })
});
```

要点：

- BeforeToolCallResult 支持 block、reason、args（改写参数）与 terminate；**没有独立的沙箱**。
- 路径守卫在 hook 内做规范化/边界校验，拒绝时返回可读原因；模型会收到错误并继续。
- bash 只能做启发式风险提示 + 审批，不能在文档中宣称 “安全沙箱”。
- 子进程使用 Windows Job Object 绑定生命周期；Host 退出时先终止进程树。
- 内置工具运行在 OsExecutionEnv，cwd 固定在项目根；文件写入仍走 rpi 的 FileMutationQueue（如可用）。

### 10.10 大对象（Blob）

- 触发阈值：单条工具输出 > 64 KiB、图片、附件、超长 Markdown 导出。
- 存储：%LOCALAPPDATA%\rpi-rune\blobs\<前两位>\<blake3>；DB 记录元数据。
- 事件只带 {hash, len, mime, preview}；UI 需要全文时调用 blobs.read（支持 range）。
- 校验：读取时校验长度与哈希；损坏则标记并回退到预览。
- 回收：会话删除 30 天后、未被引用、超过容量上限（默认 2 GB）按 LRU 清理；设置页可手动清理。

### 10.11 Rune 工程约束

- 应用入口使用 Rune 的 AppSpec：init 构造状态，view 纯函数渲染，poll 处理引擎事件，on_key 处理快捷键；窗口尺寸、字体、主题在启动时注入。
- 状态使用 rune::Tracked 包装；UI 线程不做阻塞 I/O。EngineClient 在独立线程读写命名管道，通过通道 + Waker 唤醒 UI。
- 事件按帧合并；时间线/代码/Diff 必须虚拟化；列表使用稳定 key；避免在 view 中 clone 大对象或做布局计算。
- 字体：内置拉丁 UI 字体与等宽字体；中文使用系统字体回退（Microsoft YaHei UI / Noto Sans CJK），启动时验证字形覆盖。
- 图形后端：Windows 默认 DX12；提供 wgpu 后端开关；对不支持的 GPU/驱动显示诊断与降级提示（软件/WARP 能力需在 M0 验证）。
- 测试：使用 Rune 的无头快照/元素树/脚本输入能力（参考 opencode-rune 的 --snap/--tree/--script），对关键页面做像素与结构断言。
- 不使用 Rune 的 Luau 插件作为产品扩展机制；UI 功能以 Rust feature crate 编译进应用，运行时能力通过 Host 协议提供。

### 10.12 替代方案评估

| 方案 | 结论 | 原因 |
| --- | --- | --- |
| 单进程（Rune + rpi） | 否 | 原生插件/模型网络/工具执行与 UI 共享崩溃域；UI 线程易被阻塞 |
| Tauri / Electron / WebView | 否 | 违背纯 Rust 与无 WebView 目标；内存/启动/一致性成本高 |
| 直接修改 opencode-rune | 否 | 绑定 OpenCode Server 协议与 Luau 插件；业务面过大，改造成本高于新建 |
| 驱动 rpi --server / --mode rpc | 否 | 单会话子进程、命令集有限，缺少项目/资源/MCP/插件管理 |
| 使用 GPUI 或其他 Rust GUI | 否 | 需求指定 Rune；且 Rune 已在 opencode-rune 验证复杂界面 |
| Host 每项目一进程 | 暂不 | 隔离更好但内存/启动成本高；V1 用单 Host + 安全模式，P2 再评估 |

---

## 11. MCP 详细设计

### 11.1 目标

- 让用户在 GUI 中管理 MCP Server，按项目启用，工具以原生 Agent Tool 形式参与对话。
- 安全默认：项目配置受信任门控，新工具需审批，密钥不落盘。
- 与生态兼容：支持 stdio、Streamable HTTP、旧版 SSE、OAuth 2.1；配置格式尽量兼容 mcpServers。

### 11.2 非目标（V1）

- MCP Sampling、Roots、Elicitation。
- MCP Resources/Prompts 的完整 UI（P2）。
- 内置托管 MCP Server、自动安装 Node/Python。
- 跨机器/远程 MCP 代理。

### 11.3 技术选型

- 优先使用官方 Rust SDK rmcp，锁定版本，封装 McpTransport / McpClient 两个 trait。
- 如果 rmcp 暂不支持某传输/协议版本，crates/mcp 内部可用 tokio + serde_json 实现 JSON-RPC 行协议作为 fallback；不让上层依赖具体 SDK 类型。
- 协议版本以握手协商为准；UI 显示双方版本，不兼容时给出明确错误。

### 11.4 传输

| 传输 | 适用 | 实现要点 |
| --- | --- | --- |
| stdio | 本地进程 | tokio::process::Command；stdin/stdout 行分隔 JSON-RPC；stderr 日志；Windows Job Object；env 白名单 |
| Streamable HTTP | 远程/本地 HTTP | POST JSON-RPC；Accept: application/json, text/event-stream；Mcp-Session-Id；SSE 解析；OAuth |
| SSE（legacy） | 旧 Server | GET 事件流 + POST endpoint；标记 deprecated；仅显式启用 |
| 未来 | WebSocket | 暂不支持 |

### 11.5 配置

全局：~/.rpi/agent/mcp.json；项目：<project>/.rpi/mcp.json。项目覆盖全局同名 Server（需信任）。

```json
{
  "version": 1,
  "servers": {
    "github": {
      "transport": "stdio",
      "command": "github-mcp-server",
      "args": ["stdio"],
      "cwd": null,
      "env": {
        "GITHUB_TOKEN": "${keyring:rpi-rune/mcp/github/GITHUB_TOKEN}"
      },
      "enabled": true,
      "autoStart": true,
      "timeoutMs": 30000,
      "toolApproval": "ask",
      "toolAllowlist": null,
      "toolDenylist": ["delete_repository"]
    },
    "remote-docs": {
      "transport": "http",
      "url": "https://mcp.example.com/mcp",
      "headers": {
        "Authorization": "Bearer ${keyring:rpi-rune/mcp/remote-docs/token}"
      },
      "enabled": true,
      "timeoutMs": 20000,
      "toolApproval": "ask"
    }
  }
}
```

规则：

- 配置文件可提交到仓库（团队共享），但不得包含明文密钥；支持 ${env:NAME} 与 ${keyring:service/account}。
- 启用/禁用、信任、UI 元数据存 App DB（机器本地），避免把个人状态写进项目。
- 导入兼容 Claude Desktop 风格的 { "mcpServers": { ... } }，转换为内部格式并提示差异。
- 未知字段保留（serde(flatten)），避免破坏其他客户端配置。

### 11.6 生命周期

```
Disabled → Starting → Initializing → Ready → (Degraded | Stopped | Error)
                ↑                         │
                └────── restart ──────────┘
```

- **启动**：解析配置 → 校验信任 → spawn/连接 → initialize → notifications/initialized → tools/list。
- **缓存**：工具列表带 schema 哈希；收到 notifications/tools/list_changed 时刷新。
- **健康**：每 30s ping；连续 3 次失败标记 Degraded，后台重连。
- **重启**：指数退避 1s/2s/4s/…/30s；用户手动重启立即执行并重置。
- **停止**：先 shutdown（如支持），再终止进程树；释放端口/句柄。
- **退出**：Host 关闭时并行停止所有 Server，超时 3s 强杀。

### 11.7 工具桥接

- 名称：mcp__{server_key}__{tool_name}，sanitize 为 [a-zA-Z0-9_-]，最长 64；冲突加 6 位哈希后缀。
- Schema：透传 JSON Schema；对不支持的关键字（如 $ref）做展开/降级，记录诊断。
- 结果：MCP content 转为 AgentToolResult.content；structuredContent 放入 details；isError 映射错误。
- 限制：单次输出 1 MiB（可配），超限截断并写 Blob；调用超时默认 60s；并发上限按 Server（默认 4）。
- 取消：取消 token → 取消 HTTP 请求/发送 notifications/cancelled（如协议支持）→ 超时后丢弃结果。
- 审批：默认 ask；支持按 Server/工具设置 auto（仅限用户显式信任的只读工具）、deny。
- 工具变更：schema 哈希变化 → 旧 “始终允许” 失效 → UI 提示重新审阅。

### 11.8 OAuth

- 流程：401 + WWW-Authenticate → 读取 Protected Resource Metadata → 授权服务器元数据 → 动态客户端注册（如支持）→ PKCE 授权码 → loopback 回调 → token。
- 浏览器：ShellExecuteW 打开系统默认浏览器；回调监听 127.0.0.1:0，state 校验，60s 超时。
- Token：access/refresh/expiry 存 Keyring；请求前 60s 刷新；刷新失败标记需要重新登录。
- 登出：删除 Keyring 条目 + 清内存 token；不删除 Server 配置。
- 安全：只允许 HTTPS（localhost 例外）；校验 issuer/audience；不在日志打印 token/authorization code。

### 11.9 UI

- 列表：状态灯、名称、传输、工具数、最后错误、启用开关。
- 详情：概览 / 工具 / 日志 / 配置（高级 JSON）。
- 添加向导：预设（Filesystem、Git、Fetch、自定义）→ 表单 → 测试 → 工具审阅 → 保存。
- 工具表：名称、描述、风险注解、启用、最近调用、查看 schema。
- 日志：级别过滤、搜索、复制、导出；默认隐藏 Authorization/Token/Env 值。
- 项目未信任：显示 “项目 MCP 未加载”，提供信任入口。

### 11.10 失败与诊断

| 场景 | 行为 |
| --- | --- |
| 命令不存在 | 显示 MCP_SPAWN_FAILED，给出 PATH/命令提示；不重试到无限 |
| 握手超时 | 显示协议版本与最后日志；允许调大超时 |
| 认证失败 | 显示 OAuth 登录按钮；不自动弹浏览器（除非用户点击） |
| 工具调用超时 | 返回工具错误给模型；UI 显示可重试 |
| Server 崩溃 | 自动重启；连续失败进入 Error，停止自动重启 |
| 输出过大 | 截断 + Blob；模型收到截断提示 |
| 协议不兼容 | 显示双方版本；禁用该 Server；不崩溃 |

---

## 12. 插件详细设计

### 12.1 插件模型

- 插件是 Rust cdylib，通过 rpi-plugin-sdk 的稳定 C ABI（当前 v4）注册能力。
- Host 使用 rpi-extensions 的 loader，加载到 Host 进程；**不做进程内沙箱**。
- 可注册：工具、Provider、资源发现、事件处理器、命令（命令的 TUI/面板 UI 不支持）。
- 插件与 Host 可以使用不同 Rust 版本/编译器；ABI 边界只传 #[repr(C)] 类型与 JSON 字符串。

### 12.2 目录与安装

```
%LOCALAPPDATA%\rpi-rune\plugins\<name>\<version>\<name>.dll
%LOCALAPPDATA%\rpi-rune\plugins\<name>\current.json   # 指向活动版本
<project>/.rpi/extensions/<name>.dll                 # 项目链接/开发
~/.rpi/agent/extensions/<name>.dll                   # rpi 全局插件（兼容）
```

- 安装：复制到版本目录 → 计算 SHA-256 → 读取/导出能力声明（加载时）→ 写 DB → 默认禁用/未信任。
- 更新：新版本目录 + 原子切换 current.json；旧版本保留一个用于回滚。
- 卸载：停止相关会话/Host 后删除；运行中拒绝覆盖。
- 项目插件：只记录路径，不复制；信任绑定哈希；文件变化后重新确认。

### 12.3 信任与安全

原生插件拥有当前用户全部权限，必须明确告知：

1. 首次加载前显示：名称、版本、路径、SHA-256、签名者（若可验证）、注册能力、来源。
2. 默认不信任；项目插件默认不自动加载。
3. 信任记录绑定哈希；更新/文件变化后失效。
4. 插件可注册 Provider，从而接触 API Key/请求；对项目插件默认禁用 Provider 注册（P1 可配置）。
5. 连续崩溃：Host 记录最后加载的插件；3 次/10 分钟内崩溃则进入 “安全模式”（禁用所有插件/MCP 自动启动），并提供诊断导出。

### 12.4 生命周期与 reload

- 插件在项目运行时首次创建会话时懒加载；同一项目内复用 registry/keepalive。
- 启用/禁用/安装/更新只影响新会话；UI 提供 “重启项目引擎”。
- 重启流程：停止新请求 → 等待运行中会话结束或确认中断 → 释放 keepalive → 重新加载 → 新 Harness。
- Windows 不允许卸载仍被线程使用的 DLL；Host 采用 “进程级重启” 作为可靠回滚手段。

### 12.5 UI

- 表格：名称、版本、ABI、范围、状态、能力、大小、哈希前 12 位。
- 详情：清单、路径、签名、工具/Provider 列表、加载诊断、日志。
- 操作：安装、更新、启用/禁用、信任/撤销、在 Explorer 显示、卸载、重启引擎。
- 错误：ABI 不匹配、缺少依赖 DLL、初始化 panic、SDK 版本过旧；提供复制诊断。
- 兼容性说明：Rune UI 扩展不通过 rpi 插件实现；插件注册的 TUI 面板/自定义渲染器在桌面端显示为 “不支持”。

### 12.6 ABI 兼容矩阵

| Host | 插件 ABI | 行为 |
| --- | --- | --- |
| v1 | v4 | 支持 |
| v1 | v3 | 明确拒绝并提示升级插件 |
| v1 | 未来 v5 | 拒绝并提示升级 Host |
| 缺失/损坏 | 任意 | 拒绝，不执行 |

> 具体 ABI 号以 rpi-plugin-sdk 常量为准；UI 展示 Host 期望值与插件声明值。

---

## 13. Skills 详细设计

### 13.1 格式与发现

- 目录：<project>/.rpi/skills/、~/.rpi/agent/skills/；兼容 rpi 的递归发现（SKILL.md 优先，根级 .md 也可）。
- 文件：

```markdown
---
name: rust-review
description: Review Rust changes for ownership, error handling, and unsafe boundaries.
disable-model-invocation: false
---

# Rust Review

When reviewing...
```

- 校验：name ≤ 64 字符、description ≤ 1024 字符、YAML 合法；失败显示 parse_failed / invalid_metadata，不进入系统提示。
- 冲突：项目覆盖全局（rpi project-wins）；UI 显示被遮蔽项。

### 13.2 加载与系统提示

Host 使用：

```rust
let loaded = rpi_harness::skills::load_skills_with_precedence(&env, &dirs).await;
let visible: Vec<Skill> = loaded.skills.into_iter()
    .filter(|s| app_db.is_skill_enabled(&s.file_path))
    .collect();
let listing = rpi_harness::skills::format_skills_for_system_prompt(&visible);
```

- 列表路径使用 XML 转义；显式 /skill:name 调用使用未转义正文（rpi 的两条路径不可合并）。
- 禁用/模型不可见只影响注入，不删除文件；与 CLI 共享时，CLI 仍按文件加载（在 UI 中明确提示差异）。
- 项目 Skills 受信任门控；未信任时完全不加载。

### 13.3 管理功能

- 列表：搜索、范围筛选、状态、模型可见、最近修改、路径。
- 编辑器：frontmatter 表单 + Markdown 正文；实时诊断；保存原子写（临时文件 + rename）。
- 新建向导：空白 / Review / Test / Docs 模板；选择范围与名称。
- 导入：目录/ZIP；拒绝符号链接、..、超大文件；冲突时重命名/跳过/替换。
- 导出：ZIP（含相对路径）；不导出密钥。
- 测试：打开新会话并预填 /skill:name；不自动发送。
- 文件监听：外部修改后刷新；有未保存编辑时提示合并/放弃。

### 13.4 安全

- Skill 本质是提示词注入；项目 Skill 必须信任后加载。
- 展示完整正文与来源；标记 “会指示模型使用工具”。
- 不在日志中记录 Skill 正文（仅路径/哈希）。

---

## 14. 安全与隐私

### 14.1 威胁模型

| 资产 | 威胁 | 控制 |
| --- | --- | --- |
| 项目文件 | 模型/恶意 Skill 指示删除/外传 | 工具审批、路径守卫、Diff 预览、Git 变更可见 |
| API Key / Token | 日志、配置、会话泄露 | Keyring、日志脱敏、配置只存引用、导出过滤 |
| 本机 IPC | 其他本地进程冒充 UI | 命名管道 ACL + 每次启动随机 token + 常量时间比较 |
| 原生插件 | 恶意 DLL 执行任意代码 | 显式信任、哈希绑定、来源提示、安全模式；不宣称沙箱 |
| MCP Server | 恶意工具描述/输出、命令注入、数据外传 | 信任门控、审批、输出截断、日志脱敏、禁止自动安装 |
| 会话数据 | 明文 JSONL 被其他用户读取 | 依赖 NTFS ACL/BitLocker；P2 评估应用级加密 |
| 供应链 | 依赖/更新包被篡改 | 锁文件、签名更新、SHA-256、SBOM、cargo audit |
| 提示注入 | 网页/文件内容指示 Agent 泄密 | 审批、工作区边界、系统提示安全规则、不可信内容标记 |

### 14.2 信任 vs 审批

- **项目信任**：是否加载项目自带的 Skills/插件/MCP/系统提示文件。默认关闭。
- **工具审批**：单次工具调用是否允许。默认对写操作/命令/MCP/插件开启。
- 两者独立：信任项目不等于自动允许 rm -rf；审批一次也不等于信任项目配置。

### 14.3 密钥管理

- Windows Credential Manager（通过 keyring crate）；服务名 rpi-rune。
- models.json 保持 rpi 兼容：只写 ${env:...} 引用，或省略 apiKey；**不要把 ${keyring:...} 写进 models.json**，因为 rpi CLI 不识别该语法。App 在内存中用 Keyring 解析出的凭据构造 RuntimeConfig/AuthStore，再交给 rpi-runtime。
- 导入 auth.json 时提示 “明文文件”，迁移后建议删除；不自动删除用户文件。
- 日志/诊断包过滤：Authorization、api_key、token、Cookie、Set-Cookie、环境变量值。
- 内存中的密钥使用 secrecy/zeroize（评估）避免 Debug 输出。

### 14.4 工具执行边界

- 文件工具：规范化路径，必须位于项目根；拒绝 .. 逃逸、UNC 设备路径、ADS、保留设备名；符号链接解析后仍在根内。
- 命令工具：审批 + 风险提示 + 可选命令黑名单；cwd 固定项目根；不继承敏感环境变量（复用 rpi is_host_private_env）。
- 网络：Provider/MCP 只走配置的 endpoint；支持系统代理；不允许模型任意指定 URL（除非工具明确提供）。
- 子进程：Job Object 绑定；Host 退出/取消时终止进程树。
- 插件：完整用户权限；信任前置；不加载未信任 DLL。

### 14.5 隐私

- 默认不发送遥测；首次启动说明数据去向（仅 Provider 请求）。
- 会话、日志、附件本地存储；导出/删除由用户控制。
- 崩溃上传需显式同意；诊断包默认本地。
- 企业部署可关闭更新检查/遥测/自动标题。

---

## 15. 性能与容量

### 15.1 目标

| 场景 | 目标 | 测量方法 |
| --- | --- | --- |
| UI 冷启动首帧 | p50 ≤ 800ms / p95 ≤ 1.5s | ETW/内部 mark，参考机 |
| Host 就绪 | p50 ≤ 1.5s / p95 ≤ 3s | system.ready 时间 |
| 打开项目（1 万文件） | ≤ 300ms 首屏 | 文件树首层 |
| 切换会话（缓存） | ≤ 150ms | 点击到首屏 |
| 冷开 1 万条会话 | ≤ 1.5s | 首屏 + 可滚动 |
| 冷开 10 万条会话 | ≤ 5s，分页 | 首屏 + 后台加载 |
| 流式 | 1k delta/s ≥ 55fps | 帧时间 |
| 首 token 展示 | provider 首包后 ≤ 100ms | 事件时间戳 |
| 审批弹窗 | ≤ 50ms | 点击到可见 |
| 取消 | ≤ 500ms UI 反馈 | 按钮到状态 |
| 搜索 1 万会话 | ≤ 300ms | FTS 查询 |
| 内存（空闲） | UI ≤ 180MB，Host ≤ 150MB | 私有工作集 |
| 单活跃会话增量 | ≤ 50MB（10k 消息文本） | 采样 |
| 安装包 | ≤ 120MB（两二进制 + 字体） | 构建产物 |

> 以上为目标而非承诺；以 CI 基准与 Beta 实测校准。

### 15.2 技术手段

- **UI**：时间线虚拟化（按 Turn/消息），只布局可视区 + 缓冲；流式尾部增量布局；Markdown AST 缓存；代码高亮按可见行；图片异步解码 + 缩略图；避免每帧全量 diff。
- **事件**：16ms 合并；delta 只传增量；结构事件立即；大输出 Blob；背压时快照重同步。
- **Host**：tokio 多线程；每会话 actor；文件 I/O 走 blocking pool 并有上限；JSONL 冷启动分页；SQLite WAL + 批量写。
- **会话**：只加载活动分支；历史分页；压缩后保留原始 Entry；关闭非活动会话释放 Harness（保留索引）。
- **启动**：UI 先画壳，再连 Host；Host 并行扫描项目；插件/MCP 懒加载；字体/图标按需。
- **构建**：UI/Host 分离依赖；dev 使用 opt-level 1 依赖；发布 thin/fat LTO + PGO（可选）；sccache。

### 15.3 容量上限（默认）

| 项 | 默认 | 可配置 |
| --- | --- | --- |
| 单会话加载消息 | 500 条/页 | 是 |
| 单工具输出内联 | 64 KiB | 是 |
| 单工具输出 Blob | 16 MiB | 是 |
| 附件单文件 | 20 MiB | 是 |
| 会话附件总大小 | 200 MiB | 是 |
| Blob 总容量 | 2 GiB | 是 |
| MCP 日志 | 5 MiB/Server | 是 |
| 并发活跃会话 | 4（可配 1–16） | 是 |
| 并发模型请求 | 8 | 是 |

---

## 16. 可靠性与可观测性

### 16.1 崩溃恢复

- UI 崩溃：Host 继续运行；重启 UI 自动连接并恢复标签/草稿（草稿定期落盘）。
- Host 崩溃：UI 显示断线；自动重启 Host（指数退避，最多 3 次）；会话从 JSONL 已提交帧恢复；运行中的 run 标记 Interrupted，不自动续跑。
- 会话 JSONL 损坏：只读打开到最后一个可解析帧；提供 “导出可读部分”“复制备份”“新建会话”。
- SQLite 损坏：重命名损坏文件并重建索引；不触碰会话 JSONL。
- 更新失败：保留旧版本；启动失败 3 次自动回滚并提示。

### 16.2 日志

- tracing + 滚动文件（默认 7 天/100MB）；UI 日志与 Host 日志分开。
- 字段：session_id、project_id、request_id、tool、mcp_server、plugin、duration_ms。
- 脱敏：密钥、Authorization、Cookie、环境变量值、用户主目录（可配置）。
- 用户可在设置中打开 “详细日志”，下次启动生效；诊断包包含版本矩阵、配置摘要、最近日志、崩溃转储。

### 16.3 指标

本地指标（不上传）：启动耗时、帧时间、会话打开耗时、事件队列深度、MCP 重启次数、插件加载耗时、审批等待时长、崩溃次数。
可选 OTLP 导出（企业/开发），默认关闭。

### 16.4 安全模式

触发条件：10 分钟内 Host 崩溃 ≥ 3 次，或某插件/MCP 连续失败。
行为：启动时禁用插件、禁用 MCP 自动启动、禁用项目资源；显示诊断页；允许逐项重新启用。

---

## 17. 测试策略

### 17.1 测试金字塔

| 层级 | 内容 | 工具 |
| --- | --- | --- |
| 单元 | 协议编解码、路径守卫、审批策略、配置迁移、MCP schema 转换、标题生成 | cargo test |
| 集成 | 用 Faux Provider 跑完整 Agent 循环：文本/Thinking/工具/取消/恢复 | rpi-ai::providers::faux |
| Host | 项目/会话 CRUD、JSONL 兼容、锁冲突、崩溃重启、Blob | 临时目录 + 真实文件 |
| MCP | Mock stdio/HTTP Server：握手、工具、通知、错误、OAuth | 自研 testkit mock |
| 插件 | fixture cdylib：注册工具/Provider、ABI 不匹配、panic | cargo build + loader |
| UI | 无头渲染快照、元素树、脚本输入 | Rune headless（参考 opencode-rune --snap/--tree） |
| E2E | 安装、首次启动、添加项目、对话、审批、MCP、更新 | Windows VM + 脚本 |
| 性能 | 启动、会话打开、流式、搜索、内存 | 基准 harness + ETW |
| 安全 | IPC fuzz、路径穿越 corpus、密钥泄露扫描、依赖审计 | cargo fuzz、cargo audit |

### 17.2 必测场景

1. **确定性 Agent**：Faux Provider 脚本产生 text/thinking/tool_call；断言事件顺序、JSONL、UI 折叠。
2. **审批**：允许/拒绝/始终/超时；拒绝后文件未变；参数改写生效。
3. **崩溃**：Host 在流式/工具执行/写 JSONL 时被杀；重启后可读、可恢复。
4. **锁冲突**：CLI 打开同一会话时 GUI 只读；CLI 关闭后可写。
5. **MCP**：stdio 进程崩溃、握手超时、工具超大输出、OAuth 401/refresh、Server 返回恶意 schema。
6. **插件**：未信任不加载；ABI 不匹配不崩溃；插件 panic 后 Host 安全模式。
7. **Skills**：同名冲突、非法 frontmatter、禁用后系统提示不含、项目未信任不加载。
8. **路径**：..、符号链接、UNC、ADS、大小写、长路径。
9. **UI**：100/125/150/200% 缩放；浅/深/高对比；中/英；键盘全流程。
10. **更新**：签名失败、哈希失败、安装中断、回滚。

### 17.3 质量门禁

- cargo fmt --check、cargo clippy -D warnings、cargo test 全绿。
- 架构 guardrails：依赖方向、文件大小、无跨 feature 依赖。
- 性能基准回退 > 10% 阻断合并。
- 安全扫描：无高危依赖漏洞；无明文密钥。
- UI 快照差异需人工确认。
- 每个 P0 需求必须有对应测试或 E2E 用例。

---

## 18. 打包、发布与更新

### 18.1 产物

| 产物 | 说明 |
| --- | --- |
| rpi-rune.exe | Rune UI |
| rpi-rune-host.exe | Agent Host |
| rpi-rune-<version>.msi | 每用户安装，无需管理员 |
| latest.json | 更新清单（版本、URL、SHA-256、签名、最低协议） |
| sbom.json | 依赖清单 |
| 符号文件 | 私有符号服务器，用于崩溃分析 |

### 18.2 安装

- 默认安装到 %LOCALAPPDATA%\Programs\RPI Rune。
- 创建开始菜单快捷方式、可选桌面快捷方式、注册 rpirune:// 协议。
- 不修改系统 PATH；不安装驱动/服务。
- 卸载：停止 Host/UI；删除程序文件；询问是否保留用户数据（默认保留）。
- 升级：安装器检测运行中进程，提示关闭；Host drain 后退出。

### 18.3 自动更新

1. 检查 latest.json（HTTPS，ETag/缓存）。
2. 校验清单签名（ed25519/minisign 公钥内置）。
3. 下载 MSI 到 updates/<version>；校验 SHA-256 + Authenticode。
4. 提示用户；保存工作；退出 Host；静默安装；重启。
5. 启动成功写 boot.ok；连续失败 3 次回滚到上一版本。

- 支持稳定/测试通道；企业可禁用更新。

### 18.4 签名与供应链

- 所有发布二进制 Authenticode 签名（EV 证书优先）。
- 更新清单签名密钥离线保管；CI 只有签名步骤可访问。
- Cargo.lock + 固定工具链 + 依赖审计；发布附 SBOM 与第三方许可。
- 插件不强制签名，但 UI 显示签名状态；未签名插件需更醒目的警告。

### 18.5 版本策略

- App SemVer；协议 major.minor；Host/UI 必须 major 一致，minor 向后兼容。
- 与 rpi 的兼容矩阵写入发布说明：rpi crate 版本、插件 ABI、会话 JSONL 版本。
- 数据库 schema 只向前迁移；迁移前自动备份；不支持降级（回滚版本使用备份）。

---

## 19. 里程碑与排期

假设：2 名 Rust 工程师（1 UI/Rune、1 Host/rpi）+ 0.5 名设计 + 0.5 名 QA；工程关键路径约 19 周，叠加测试/加固/缓冲约 24 周到公开 Beta。

| 阶段 | 周期 | 交付 | 退出条件 |
| --- | --- | --- | --- |
| **M0 技术验证** | 2 周 | Rune 窗口 + 管道 + rpi Faux Agent 流式；启动/内存基线 | 端到端 demo；性能达标；无架构阻断 |
| **M1 壳与项目** | 3 周 | 主窗口、主题、项目列表/添加/信任、文件树、设置骨架 | 可打开项目并浏览文件 |
| **M2 会话与对话** | 4 周 | 会话 CRUD/标签、流式、Markdown、Thinking、取消、JSONL 恢复 | 可完成一次真实对话并重启恢复 |
| **M3 工具与审批** | 3 周 | 内置工具、Diff、审批、路径守卫、Blob、变更面板 | 写文件/命令必须审批；拒绝安全 |
| **M4 资源管理** | 4 周 | Skills 管理、MCP stdio/HTTP、插件列表/信任/启停 | 三类资源可管理并影响新会话 |
| **M5 Windows 与 Beta** | 3 周 | MSI、更新、单实例/深链/通知、i18n/a11y、性能/安全加固 | Beta 验收清单通过 |
| **M6 1.0 加固** | 持续 | OAuth、搜索、导出、崩溃归因、文档 | 1.0 门槛 |

> 排期不含法务/设计品牌、插件注册表运营、MCP 生态适配等外部依赖。

### 19.1 人力估算（人周）

| 工作流 | 估算 |
| --- | --- |
| Rune 壳/设计系统/时间线 | 10 |
| 项目/文件/Git | 5 |
| 会话/Host/协议 | 8 |
| 工具/审批/Blob | 5 |
| MCP | 6 |
| 插件 | 4 |
| Skills | 3 |
| 模型/Keyring/设置 | 4 |
| 搜索/导出/导入 | 3 |
| Windows 安装/更新/通知 | 5 |
| 测试/性能/安全 | 8 |
| **合计** | **约 61 人周**（2.5 人约 24 周；关键路径 19 周，含缓冲/1.0 加固 22–24 周） |

---

## 20. 验收标准

### 20.1 核心流程（Given / When / Then）

**AC-01 添加项目与信任**

- Given 用户选择一个包含 .rpi/skills、.rpi/extensions、.rpi/mcp.json 的目录
- When 确认添加
- Then 项目出现在侧栏；显示信任对话框并列出将加载的资源；选择 “暂不信任” 后，项目 Skills/插件/MCP 均不加载；重启后项目仍在列表。

**AC-02 会话流式与持久化**

- Given 已配置可用 Provider
- When 发送一条消息
- Then 首 token 在 provider 首包后 100ms 内显示；文本/Thinking/工具卡按序更新；完成后 JSONL 落盘；关闭并重开会话可见完整内容。

**AC-03 工具审批**

- Given 默认策略 edit = ask
- When 模型调用 edit
- Then UI 显示文件路径与 Diff；选择拒绝后文件字节不变，模型收到拒绝原因并继续；选择允许后文件修改成功并记录审批。

**AC-04 崩溃恢复**

- Given 会话运行中
- When 强制结束 Host 进程
- Then UI 在 2s 内显示断线；Host 自动重启；会话标记 “已中断”；用户可恢复；已提交消息不丢失；恢复前不产生模型费用。

**AC-05 MCP stdio**

- Given 添加一个 stdio MCP Server
- When 点击测试
- Then 握手成功并显示工具列表；在会话中启用后工具可调用；禁用后新会话不再出现；Server 进程退出后 Host 不崩溃且状态为 Error/自动重启。

**AC-06 插件信任**

- Given 安装一个本地 DLL
- When 未信任
- Then Host 不加载该 DLL；UI 显示 “未信任”；信任后新会话可使用其工具；ABI 不匹配时显示错误且 Host 存活。

**AC-07 Skills 冲突**

- Given 项目与全局存在同名 Skill
- When 新建会话
- Then 项目版本生效；UI 显示冲突与被遮蔽项；禁用项目版本后全局版本生效；未信任项目时不加载任何项目 Skill。

**AC-08 安全边界**

- Given 未信任项目包含 .rpi/extensions/evil.dll 与项目 MCP
- When 打开项目并新建会话
- Then 不加载 DLL、不启动项目 MCP、不注入项目 Skills；UI 明确提示原因。

**AC-09 性能**

- Given 1 万条消息的会话
- When 打开并滚动
- Then 首屏 ≤ 1.5s；滚动 ≥ 55fps；内存增量 ≤ 100MB；流式期间输入框可操作。

**AC-10 安装与更新**

- Given 干净的 Windows 11 x64
- When 以普通用户安装 MSI 并启动
- Then 无管理员权限要求；无 Node/WebView 依赖；首次启动完成 Provider 配置；更新包签名校验失败时拒绝安装并保留旧版本。

### 20.2 发布检查清单

- [ ] 所有 P0 需求有测试/验收证据
- [ ] 性能基准达标且无 >10% 回退
- [ ] 安全评审通过（IPC、路径、密钥、插件、MCP）
- [ ] 无障碍：键盘 + Narrator/NVDA 核心流程
- [ ] 中英文完整；CJK 字体回退正常
- [ ] 安装/卸载/升级/回滚在干净 VM 验证
- [ ] 崩溃转储与诊断包可用
- [ ] 许可证/SBOM/隐私说明就绪
- [ ] 文档：用户指南、MCP/插件/Skills 编写指南、故障排查

---

## 21. 风险与对策

| 风险 | 概率/影响 | 对策 |
| --- | --- | --- |
| Rune API 快速演进、破坏性变更 | 高/高 | 锁定 rev；UI 层隔离；CI 固定版本；关键修复上游贡献；保留升级预算 |
| rpi 缺少 MCP/桌面所需 API | 高/中 | 独立 crate 适配；只对通用缺口提 PR；避免 fork 核心；行为测试锁兼容 |
| 原生插件导致 Host 崩溃 | 中/高 | 信任/哈希；安全模式；崩溃归因；P2 进程隔离；文档明确风险 |
| Windows GPU/驱动多样导致渲染问题 | 中/高 | DX12 默认 + wgpu/WARP 回退验证；兼容性诊断；Beta 设备矩阵 |
| 构建时间长/二进制大 | 高/中 | UI/Host 拆分；thin LTO；sccache；PGO 仅发布；依赖裁剪 |
| 范围蔓延成 IDE | 高/中 | 明确非目标；文件树只读 + 外部编辑器；终端/浏览器后置 |
| 提示注入/工具误操作 | 中/高 | 默认审批；路径守卫；Diff 预览；不可信内容标记；安全文案 |
| 会话与 CLI 互操作破坏 | 中/高 | 复用 rpi 路径/格式/锁；兼容性测试；不重写 JSONL |
| 密钥/隐私泄露 | 中/高 | Keyring；日志脱敏；诊断包过滤；安全测试 |
| 团队 Rune 经验不足 | 中/中 | M0 spike；参考 opencode-rune；内部培训；先做纵向切片 |
| 许可证问题 | 低/高 | 立项前法务确认 Rune/依赖许可证；SBOM |

---

## 22. 开放问题

| # | 问题 | 建议默认 |
| --- | --- | --- |
| 1 | 产品正式名称/品牌 | 暂用 RPI Rune，Beta 前定名 |
| 2 | V1 是否多窗口 | 单窗口；Host 支持多客户端，P1 再加 |
| 3 | Host 每用户还是每项目 | 每用户单 Host；项目逻辑隔离；插件崩溃先靠安全模式，P2 再评估每项目 Host |
| 4 | 是否内置 Node 以支持 npx MCP | 不内置；检测并提示用户安装；提供 Rust/二进制 Server 预设 |
| 5 | 插件注册表来源 | 复用 rpi 扩展清单/Registry，P2 做应用内浏览 |
| 6 | 遥测默认 | 关闭；首次启动说明，可 opt-in |
| 7 | 会话是否应用级加密 | V1 依赖 BitLocker/NTFS；P2 评估 SQLCipher/加密容器 |
| 8 | 最低 Windows 版本 | Win10 22H2 x64；Win11 为主 |
| 9 | mac/Linux 是否同期 | 架构不写死 Windows，但 V1 不验收 |
| 10 | Rune 许可证 | 以仓库 LICENSE 为准，立项前法务确认 |

---

## 23. 附录

### 附录 A：目录布局

```
<project>/
├─ .rpi/
│  ├─ settings.json          # rpi 兼容设置（sessionDir 等）
│  ├─ sessions/              # 会话 JSONL（rpi 兼容）
│  ├─ skills/                # 项目 Skills
│  ├─ prompts/               # 提示模板（P1）
│  ├─ extensions/            # 项目插件（受信任门控）
│  └─ mcp.json               # 项目 MCP（可提交）
├─ src/
└─ Cargo.toml

%LOCALAPPDATA%\rpi-rune\
├─ state.db                  # SQLite 索引/设置
├─ settings.json             # UI 设置（可导出）
├─ host.json                 # 管道名/pid/token 文件（ACL）
├─ logs/
├─ blobs/
├─ trash/sessions/
├─ crashes/
├─ updates/
└─ plugins/<name>/<version>/
```

### 附录 B：配置示例

**~/.rpi/agent/models.json（兼容 rpi，不含明文 Key）**

```json
{
  "providers": {
    "gateway": {
      "api": "openai-completions",
      "baseUrl": "https://api.example.com/v1",
      "models": [
        { "id": "my-model", "name": "My Gateway Model", "contextWindow": 128000 }
      ]
    }
  }
}
```

> 该示例省略 apiKey：Host 从 Windows Credential Manager 读取并在内存中注入。若需要与 rpi CLI 共用，可在 models.json 中写 "apiKey": "$RPI_GATEWAY_API_KEY" 并使用环境变量，或保留 CLI 自己的 auth.json。

**%LOCALAPPDATA%\rpi-rune\settings.json（App 私有）**

```json
{
  "version": 1,
  "appearance": { "theme": "system", "zoom": 1.0, "reducedMotion": false },
  "language": "zh-CN",
  "approvals": { "edit": "ask", "write": "ask", "bash": "ask", "mcp": "ask", "plugin": "ask" },
  "sessions": { "maxActive": 4, "autoTitle": "heuristic", "approvalTimeoutSec": 300 },
  "telemetry": false,
  "updates": { "channel": "stable", "autoCheck": true }
}
```

### 附录 C：rpi API 映射与代码示意

> 以下为设计示意，具体签名以锁定的 rpi 版本为准。

**C.1 打开/创建会话**

```rust
use std::sync::Arc;
use rpi_harness::session::jsonl::{
    JsonlSessionCreateOptions, JsonlSessionRepo, JsonlSessionRepoOptions,
};
use rpi_harness::session::memory::SystemClock;
use rpi_harness::session::session::{DefaultIdGenerator, Session};
use rpi_harness::session::types::SessionStorage;
use rpi_tools::{FileSystem, OsExecutionEnv};

let env = Arc::new(OsExecutionEnv::with_cwd(project_root.clone()));
let fs: Arc<dyn FileSystem> = env.clone();
let repo = JsonlSessionRepo::with_env_cwd(JsonlSessionRepoOptions {
    fs,
    sessions_root: project_sessions_dir.to_string_lossy().into_owned(),
    clock: Arc::new(SystemClock),
    ids: Arc::new(DefaultIdGenerator::new()),
});

// 新建或按 ID 打开；打开时先 acquire_writer_lease，失败则只读。
let storage = repo.create_typed(JsonlSessionCreateOptions {
    id: None,
    parent_session_id: None,
    cwd: cwd_string,
    metadata: None,
}).await?;
let session = Session::new(storage, None);
```

**C.2 构建 Harness**

```rust
use rpi_harness::types::{AgentHarnessOptions, HarnessTool};

let mut options = AgentHarnessOptions {
    model: resolved.model.clone(),
    models: vec![resolved.provider.clone()],
    session,
    tools: tools.into_iter().map(HarnessTool::new).collect(),
    active_tool_names: active_names,
    resources,
    system_prompt: Some(composed_prompt),
    before_tool_call: Some(approval_hook),
    agent_emitter: Some(Arc::new(SessionEmitter::new(tx))),
    allow_existing_session: true,
    ..Default::default()
};

let harness = rpi_harness::agent_harness::AgentHarness::create(options).await?;
let lane = harness.lane("main");
lane.prompt_text("...", Vec::new()).await?;
```

**C.3 AgentEvent 投影**

```rust
impl SessionEmitter {
    fn project(&self, ev: rpi_agent::AgentEvent) {
        match ev {
            AgentEvent::MessageUpdate { message_id, assistant_message_event, .. } => {
                // 仅取 text_delta / thinking_delta / toolcall_delta，合并后发送
            }
            AgentEvent::ToolExecutionStart { tool_call_id, tool_name, args } => { /* tool.started */ }
            AgentEvent::ToolExecutionEnd { tool_call_id, result, is_error, .. } => { /* tool.completed + Blob */ }
            AgentEvent::TurnEnd { .. } => { /* usage / queue */ }
            _ => {}
        }
    }
}
```

**C.4 Skill 过滤与系统提示**

```rust
let loaded = rpi_harness::skills::load_skills_with_precedence(&env, &skill_dirs).await;
let visible: Vec<_> = loaded.skills.into_iter()
    .filter(|s| app_db.skill_enabled(&s.file_path))
    .collect();
let skill_listing = rpi_harness::skills::format_skills_for_system_prompt(&visible);
```

**C.5 MCP 工具适配**

```rust
#[async_trait::async_trait]
impl rpi_agent::AgentTool for McpTool {
    fn schema(&self) -> &rpi_ai::types::Tool { &self.schema }
    fn label(&self) -> &str { &self.label }

    async fn execute(
        &self,
        _tool_call_id: &str,
        params: serde_json::Value,
        signal: tokio_util::sync::CancellationToken,
        _on_update: Arc<dyn Fn(rpi_agent::ToolResultPartial) + Send + Sync>,
    ) -> Result<rpi_agent::AgentToolResult, rpi_agent::AgentError> {
        let out = self.client.call_tool(&self.remote_name, params, signal).await?;
        Ok(rpi_agent::AgentToolResult {
            content: out.content,
            details: out.details,
            usage: None,
            added_tool_names: Vec::new(),
            terminate: false,
        })
    }
}
```

### 附录 D：协议方法/事件清单

**事件（Host → UI）**

| 事件 | 载荷要点 |
| --- | --- |
| host.status | state、pid、version、uptime |
| project.changed | projectId、action |
| session.created | sessionId、projectId、snapshot |
| session.status | sessionId、status、reason |
| session.event | sessionId、seq、event（delta/tool/approval/compaction/error） |
| session.deleted | sessionId |
| resources.changed | kind（mcp/plugin/skill）、projectId |
| blob.available | hash、len、mime（对应事件引用） |
| host.log | level、target、message（仅诊断 UI） |

**命令（UI → Host，节选）**

| 方法 | 参数 | 结果 |
| --- | --- | --- |
| projects.add | {path} | {project, trustRequired} |
| projects.trust | {projectId, trusted} | {ok} |
| sessions.create | {projectId, model?, thinking?} | {sessionId} |
| sessions.open | {sessionId} | {snapshot} |
| sessions.send | {sessionId, text, attachments?, mode} | {runId} |
| sessions.abort | {sessionId} | {ok} |
| sessions.snapshot | {sessionId, before?, limit?} | {entries, leafId, stats} |
| approvals.resolve | {requestId, decision, reason?, args?} | {ok} |
| mcp.upsert | {scope, projectId?, server} | {id} |
| mcp.test | {id} | {serverInfo, tools, diagnostics} |
| plugins.install | {path, scope, projectId?} | {plugin, trustRequired} |
| plugins.trust | {id, trusted, sha256} | {ok} |
| skills.write | {path, content} | {diagnostics} |
| blobs.read | {hash, offset?, len?} | {base64} |

### 附录 E：参考实现索引

| 主题 | 参考 |
| --- | --- |
| rpi 架构 | pi-rust/docs/architecture/overview.md、reusable-runtime.md |
| 会话/恢复/压缩 | pi-rust/docs/architecture/native-durable-session.md、docs/agent/context-compaction.md |
| 插件 ABI | pi-rust/docs/extensions/authoring.md、docs/extensions/lifecycle.md |
| 远程协议（参考） | pi-rust/docs/remote/user-guide.md |
| Rune 应用壳 | opencode-rune/apps/desktop/src/lib.rs（AppSpec、rune_app） |
| 功能 crate 分层 | opencode-rune/ARCHITECTURE.md（Tier 1–4） |
| Shell Kernel | opencode-rune/crates/opencode-kernel |
| 会话时间线 | opencode-rune/crates/session-view |
| MCP 管理 UI | opencode-rune/features/mcp |
| 项目/文件树 | opencode-rune/features/projects、features/files |
| Windows 更新/安装 | opencode-rune/features/updater、apps/installer |
| 无头快照测试 | opencode-rune README（--snap / --tree / --script） |

---

## 变更记录

| 版本 | 日期 | 变更 |
| --- | --- | --- |
| v0.1 | 2026-11-29 | 初稿：产品范围、交互、架构、MCP/插件/Skills、验收与排期 |

---

> 说明：本文中的性能数字、排期和人力为立项估算，需在 M0 技术验证后校准；rpi/Rune 的具体 API 与版本以锁定 commit 的实际代码为准。
