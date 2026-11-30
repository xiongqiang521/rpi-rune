# M1 实现说明（项目 + JSONL 会话 + 会话内对话）

状态：**已构建并通过端到端验证**（2026-11-30）。

M1 在 M0 的 UI ↔ Host 链路上加入了真实的项目注册和 rpi-harness JSONL 会话：

```
Rune UI
  → projects.list / projects.add
  → sessions.list / sessions.create / sessions.open
  → sessions.prompt
  → AgentHarness（rpi-harness + rpi-agent + FauxProvider）
  → <project>/.rpi/sessions/--<cwd>--/<timestamp>_<id>.jsonl
  → session.event（SessionEvent）
  → Rune 时间线
```

![M1 reload](assets/m1-final.png)

## 1. 已实现

| 能力 | 说明 |
| --- | --- |
| 项目注册表 | 数据目录下的 projects.json（默认 %LOCALAPPDATA%/rpi-rune，可用 RPI_RUNE_DATA_DIR 覆盖）；添加、去重、持久化 |
| 项目列表 | 名称、路径、会话数；UI 侧栏选择 |
| 会话列表 | 扫描项目 .rpi/sessions，读取 JSONL header 元数据 |
| 新建会话 | 在 <project>/.rpi/sessions 创建 JSONL，写入 title 元数据 |
| 打开会话 | JsonlSessionRepo::open_by_jsonl_metadata + writer lease |
| 会话对话 | AgentHarness + AgentLane::prompt_text；事件流式回传 |
| 历史恢复 | transcript_page 读取活动分支的 user/assistant 条目 |
| 持久化 | 关闭并重启 Host/UI 后，历史仍在；已验证 4 条消息重载 |
| UI | 项目侧栏、会话侧栏、输入框、Send、流式文本、错误/状态 |

## 2. 协议新增

| 方法 | 参数 | 结果 |
| --- | --- | --- |
| projects.list | — | Vec<ProjectSummary> |
| projects.add | {path} | ProjectSummary |
| sessions.list | {project_id} | Vec<SessionSummary> |
| sessions.create | {project_id} | SessionSummary |
| sessions.open | {project_id, session_id} | SessionSnapshot |
| sessions.prompt | {project_id, session_id, text} | RunRef |

通知 session.event 的载荷变为：

```json
{
  "session_id": "01a2...",
  "event": { "type": "delta", "channel": "text", "text": "..." }
}
```

客户端现在同时处理响应（按请求 id 取回）和会话事件。

## 3. 关键实现点

- 项目路径先 canonicalize，再剥离 Windows extended-length 前缀；否则 rpi 的 cwd 编码会把问号写进会话目录名，触发 Windows error 123。
- create_typed 已持有新 journal 的 writer lease；创建流程不再二次 acquire。
- sessions.create 只创建 journal 并立即释放 lease，真正打开由 sessions.open 完成，避免同一进程重复持锁。
- 同一会话已打开时，sessions.open 直接返回现有 snapshot，不重复 acquire。
- Host 断线时清空打开会话；JSONL 已落盘，重连后可重新打开。
- 客户端用独立的 reader/writer task，避免 Windows 同步命名管道读写死锁和 select! 取消半帧。

## 4. 验证记录

| 验证 | 结果 |
| --- | --- |
| Host + m1_demo（项目/会话/对话） | 通过：JSONL 生成并写入 user + assistant 条目 |
| UI 首次加载 | 通过：项目、会话列表、历史自动加载 |
| UI 输入并发送 | 通过：脚本填入第二段 prompt，收到流式回复 |
| UI 重启重载 | 通过：4 条消息从 JSONL 恢复（2 user + 2 assistant） |
| cargo check host/client/desktop | 通过 |

## 5. 当前限制

- 模型仍是 FauxProvider；M2 接入 rpi-runtime / 真实 Provider / Keyring。
- 会话标题固定为 New session；自动标题与重命名在 M2。
- 没有项目信任、审批、文件树、MCP、插件、Skills。
- 没有 abort/steer/queue；发送期间输入被禁用。
- projects.json 是简单 JSON，不是 SQLite；M2 迁移。
- Host 仍是单连接；多窗口/重连恢复在后续。

## 6. 下一步（M2）

1. rpi-runtime 模型目录 + Provider 配置 + Windows Credential Manager。
2. 真实模型流式对话（替换 FauxProvider）。
3. 工具注册（read/write/edit/bash）与审批 hook。
4. 文件树与 Diff 视图。
5. 会话标题（首条消息/模型生成）、重命名、删除/归档。
6. SQLite 索引替换 projects.json 扫描。
