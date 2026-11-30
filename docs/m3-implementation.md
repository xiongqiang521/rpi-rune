# M3 实现说明（工具卡 + 审批预览 + 会话授权）

状态：**已构建并端到端验证**（2026-11-30）。

M3 在 M2 的“工具 + 审批”基础上补齐了可见性与易用性：

- 工具调用卡：read / write / edit / bash 的状态、参数、输出、Diff
- 审批预览：write 显示 path/content，edit 显示 -/+，bash 显示命令
- Allow for session：本会话内同一工具不再重复询问
- 真实 magpie 模型下完成 write → 审批 → 文件落盘 → read 验证
- 真实 magpie 模型下完成 edit → 审批 → 文件修改 → Diff 卡 → read 验证

![M3 tool cards](assets/m3-tool-cards.png)

## 1. 工具事件

协议新增 EngineEvent：

| 事件 | 载荷 |
| --- | --- |
| tool_started | tool_call_id、tool_name、args |
| tool_completed | tool_call_id、tool_name、is_error、output、details |

Host 从 rpi 的 ToolExecutionStart / ToolExecutionEnd 投影；输出文本截断到 8000 字符，details 保留（edit 的 diff/patch 在这里）。

UI 侧新增：

```
Item::Message(SessionEntryView)
Item::Tool(ToolCard { id, name, args, status, output, details })
```

ToolStarted 插入运行中的卡片；ToolCompleted 按 tool_call_id 更新状态、输出与 details。历史 snapshot 仍只恢复 user/assistant 文本，工具卡目前只存在于实时会话。

## 2. 工具卡

| 工具 | 卡片内容 |
| --- | --- |
| read | 路径 + 读取结果 |
| write | 路径 + 写入结果 |
| edit | 路径 + 替换结果 + details.diff |
| bash/powershell | 命令 + 输出 |
| 其他 | 名称 + args + 输出 |

edit 卡的 Diff 直接来自 rpi-tools 的 details.diff，因此和实际补丁一致。

## 3. 审批预览与授权

审批卡根据工具生成预览：

- write：path + 完整 content
- edit：每个 edits 的 - oldText / + newText
- bash/powershell：命令
- 其他：格式化 JSON

按钮：

- Allow：仅本次
- Allow for session：本会话内同名工具自动允许
- Deny：阻止并把原因返回模型

Host 的 before_tool_call 维护一个会话级 HashSet；AllowSession 后，同一工具不再进入审批。策略仅存在于当前打开的会话运行时，重开会话后重置。

## 4. 验证

| 验证 | 结果 |
| --- | --- |
| write 审批卡 | 通过：显示 path/content |
| Allow 写文件 | 通过：tool-card.txt 内容正确 |
| write 工具卡 | 通过：done + Successfully wrote |
| edit 审批 | 通过：预览 -/+ |
| Allow 编辑 | 通过：文件内容变为 edited by approval |
| edit 工具卡 | 通过：done + diff |
| read 工具卡 | 通过：done + 文件内容 |
| read 失败卡 | 通过：error + not_found |
| Allow for session | 已接入会话级放行；未单独断言第二次同名工具自动放行 |
| cargo test/check/clippy | 通过 |

## 5. 当前限制

- 工具卡不持久化；重开历史只显示文本。
- 没有 Diff 分屏/逐行评论/文件跳转。
- 没有 Keyring、Provider 设置页、模型选择器。
- 没有项目信任、文件树、Git 变更、MCP、插件、Skills。
- 审批策略是会话级临时集合，不能保存到项目/全局。
- bash/powershell 无沙箱。

## 6. 下一步（M4）

1. Windows Credential Manager + Provider/模型设置页。
2. 文件树 + Git 变更 + Diff 查看器。
3. 工具卡持久化/历史恢复。
4. 审批策略持久化（项目/全局）。
5. 项目信任、MCP、插件、Skills。
6. SQLite 索引、会话标题/重命名。
