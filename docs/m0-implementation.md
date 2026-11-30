# M0 实现说明（纵向切片）

状态：**构建与无头渲染已验证**（Rune HEAD `a32e89e`，2026-11-29）。

M0 的目标不是完整桌面端，而是先证明最关键的一条链路：

```
Rune View  ──点击──▶  EngineClient  ──命名管道──▶  Host
   ▲                                                   │
   │                                                   ▼
   └──────────  EngineEvent  ◀── rpi AgentEvent ◀── Agent + FauxProvider
```

![M0 end-to-end](assets/m0-final.png)

## 0. 验证记录

| 验证 | 结果 |
| --- | --- |
| Host + 客户端 probe | 通过：收到 RunStarted、MessageStarted、TextDelta、MessageCompleted、RunFinished |
| Rune 桌面构建 | 通过：`cargo build -p rpi-rune-desktop`（Rune 本地源码，约 3 分钟） |
| 无头快照 | 通过：`rpi-rune --snap target\m0.png` |
| 无头 demo 场景 | 通过：`rpi-rune --snap target\m0-demo.png --scene demo` |
| Host 连接 + 点击脚本 + 快照 | 通过：脚本点击 Run，Host 执行 rpi-agent，UI 收到完整回复并显示 Idle |

Rune 源码通过 `scripts/fetch-rune.ps1` 拉取到仓库同级的 `..\rune-local-build`。M1 在发布前切回官方 git rev。

## 1. 已实现

| 模块 | 文件 | 说明 |
| --- | --- | --- |
| 线协议 | `crates/protocol/src/lib.rs` | 4 字节 LE 长度 + JSON；请求/响应/通知/EngineEvent；帧测试 |
| UI 客户端 | `crates/client/src/lib.rs` | 后台连接线程、写线程、事件队列、自动重试 15s；`probe` 示例 |
| Agent Host | `apps/host/src/main.rs` | Windows 命名管道、握手、`demo.start`、rpi Agent + FauxProvider 流式事件 |
| Rune UI | `apps/desktop/src/main.rs` | 连接状态、运行按钮、流式文本、错误显示 |
| 开发脚本 | `scripts/dev.ps1` | 构建 Host 并启动桌面端 |

## 2. 协议（M0）

帧格式：`u32 little-endian length` + UTF-8 JSON，最大 8 MiB。

方法：

| 方法 | 方向 | 说明 |
| --- | --- | --- |
| `system.hello` | UI → Host | 客户端名称/版本；Host 返回版本、pid、协议、rpi 版本 |
| `system.ping` | UI → Host | 连通性探测 |
| `demo.start` | UI → Host | `{ prompt }`；Host 启动一次 rpi-agent 运行 |
| `system.shutdown` | UI → Host | 请求 Host 退出当前连接 |

通知：

| 通知 | 说明 |
| --- | --- |
| `session.event` | 载荷为 `EngineEvent`：`run_started` / `message_started` / `delta` / `message_completed` / `run_finished` / `error` |

## 3. 进程与连接

- Host 创建命名管道 `\\.\pipe\rpi-rune-m0`，一次处理一个客户端；断开后回到 accept。
- UI 启动时尝试自动启动同目录的 `rpi-rune-host.exe`（`CREATE_NO_WINDOW`）。
- 客户端连接重试 15 秒；连接后发送 hello，再启动写线程。
- 事件先写入 `Arc<Mutex<Vec<EngineEvent>>>`，通过 Rune `Waker` 唤醒 UI；UI 在 `poll` 中 drain。

## 4. 与设计文档的对应关系

| 设计文档 | M0 实现 |
| --- | --- |
| ADR-001 双进程 | `apps/desktop` + `apps/host` |
| ADR-002 本机命名管道 + 帧化 JSON | `crates/protocol` + `apps/host` |
| ADR-003 Host 嵌入 rpi | Host 使用 `rpi-agent` + `rpi-ai` |
| ADR-007 单窗口 | Rune 单窗口 |
| 流式事件合并 | M0 逐 delta 发送；M1 加入 16ms 合并 |
| Blob 大对象 | M1 |
| 项目/会话/MCP/插件/Skills | 未实现 |

## 5. 下一阶段（M1）

1. 把 `crates/protocol` 扩展为完整方法表（项目、会话、审批、模型）。
2. Host 接入 `rpi-harness`：项目 `.rpi/sessions`、JSONL、writer lease、历史分页。
3. 真实 Provider：`rpi-runtime` + Keyring，替换 FauxProvider。
4. Rune UI：项目侧栏、会话列表、会话标签、输入框、审批卡。
5. 加入事件合并、Blob、错误码与重连恢复。
6. 把 `rpi-rune-host` 作为应用后台进程管理（空闲退出/单实例）。

## 6. 已知限制

- 仅 Windows 命名管道；其他平台编译会走 stub。
- FauxProvider 的 thinking 与 text 当前只启用 text（thinking 需构造单个 AssistantMessage 多 block，M1 处理）。
- Host 在客户端断开后等待 30 秒；仍无连接则自动退出。
- 尚无持久化、项目、MCP、插件、Skills；这些是 M1+ 范围。
