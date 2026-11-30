# M2 实现说明（真实 Provider + 工具 + 审批）

状态：**已构建并端到端验证**（2026-11-30）。

M2 在三件事上把 M1 的 Faux 演示推进到可用链路：

1. rpi-runtime 解析真实 Provider / 模型 / 凭据
2. 注册 read / write / edit / bash / PowerShell 工具
3. 写类工具执行前进入审批卡；允许后由 rpi 工具层写入项目

```
Rune UI
  → sessions.prompt
  → AgentHarness（真实 Provider，例如 magpie/group/ds）
  → before_tool_call
      → read: 自动
      → write/edit/bash/powershell: approval.requested
      → UI Allow/Deny
  → rpi-tools 执行
  → AgentEvent / 最终回复
  → JSONL
```

![M2 approval](assets/m2-approval.png)

## 1. 真实 Provider

Host 在打开会话时通过 rpi-runtime 解析模型：

- 读取 RPI_CODING_AGENT_DIR/models.json（默认 %USERPROFILE%/.rpi/agent/models.json）
- 读取同目录 auth.json（可选）
- 从进程环境构造 ValueSource
- 使用 RPI_RUNE_PROVIDER / RPI_RUNE_MODEL / RPI_RUNE_THINKING 选择
- 解析失败时回退到 FauxProvider，并在会话模型标签显示 faux/faux

本地 magpie 示例（测试用）：

```json
{
  "providers": {
    "magpie": {
      "name": "Magpie",
      "api": "openai-completions",
      "baseUrl": "http://127.0.0.1:3425/v1",
      "apiKey": "magpie",
      "models": [
        {
          "id": "group/ds",
          "name": "稳定DS",
          "reasoning": true,
          "contextWindow": 1000000,
          "maxTokens": 8192
        }
      ]
    }
  }
}
```

环境变量：

```powershell
$env:RPI_CODING_AGENT_DIR = "C:/path/to/agent-dir"
$env:RPI_RUNE_PROVIDER = "magpie"
$env:RPI_RUNE_MODEL = "group/ds"
$env:RPI_RUNE_THINKING = "low"
```

会话打开后，SessionSnapshot.model 返回 magpie/group/ds，UI 底栏显示该模型。

![M2 real model](assets/m2-real-model.png)

## 2. 工具

每个会话构造 ExecutionToolContext（cwd = 项目根），注册：

| 工具 | 默认策略 |
| --- | --- |
| read | 自动 |
| write | 审批 |
| edit | 审批 |
| bash | 审批 |
| powershell（Windows） | 审批 |

read 使用 ToolReplay::Safe；写类工具默认 Never。工具 schema 来自 rpi-tools，模型可直接调用。

## 3. 审批

- before_tool_call 对非 read 工具调用 ApprovalBroker::request
- Host 发送 approval.requested：{request_id, session_id, tool, args}
- UI 渲染审批卡：工具名 + 格式化 args + Allow/Deny
- UI 调用 approvals.resolve：{request_id, decision}
- Host 解析 oneshot，返回 BeforeToolCallResult
  - Allow → 工具执行
  - Deny → 阻止并把原因返回给模型
- 超时 300 秒自动拒绝
- Host 断线时 ApprovalBroker::drop 拒绝所有挂起请求

协议新增：

| 方法/通知 | 说明 |
| --- | --- |
| approval.requested | Host → UI |
| approvals.resolve | UI → Host |

## 4. 验证

| 验证 | 结果 |
| --- | --- |
| 真实 magpie /v1/models | 可用，模型 group/ds |
| Host 解析模型 | 通过：snapshot model = magpie/group/ds |
| 真实模型回复 | 通过：UI 收到流式文本 |
| UI 输入 + 真实模型 | 通过：第二次 prompt 返回真实回复 |
| 写工具审批卡 | 通过：显示 write + path/content |
| Allow 后写文件 | 通过：m2-approval.txt 内容为 hello from Rune UI |
| 拒绝路径 | 代码路径：Deny 返回工具错误（未做自动化 UI 断言） |
| cargo check host/client/desktop | 通过 |

## 5. 当前限制

- 凭据仍来自 models.json / auth.json / 环境变量；尚无 Keyring 与设置 UI。
- 审批只支持 Allow/Deny；没有“本会话始终允许”、Diff 预览、命令风险分级。
- 工具调用卡未渲染；历史只显示 user/assistant 文本。
- bash/powershell 没有沙箱，仅审批。
- 项目信任、MCP、插件、Skills、文件树仍未接入。
- 会话标题固定；无重命名/删除/归档。
- projects.json 仍为简单 JSON。

## 6. 下一步（M3）

1. Windows Credential Manager + Provider 设置页 + 模型选择器。
2. 审批策略（每会话/项目/全局）与 Diff 预览。
3. 工具卡：read/edit/bash 的状态、输出、Diff。
4. 文件树 + Git 变更。
5. 项目信任门控项目资源。
6. SQLite 索引与会话标题/重命名。
