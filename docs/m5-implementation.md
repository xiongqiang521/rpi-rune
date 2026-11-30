# M5 实现说明（Skills 管理 + 会话注入）

状态：已构建并端到端验证（2026-11-30）。

M5 第一个切片实现 Skills：

- 自动发现项目 <project>/.rpi/skills 与全局 agent/skills
- Skills 页面：列表、范围、错误、Markdown 编辑、新建、保存
- 打开会话时把有效 Skills 交给 AgentHarnessResources，由 harness 合并进 system prompt
- 新建 skill 可填写名称，并创建标准 SKILL.md 模板

![M5 skills](assets/m5-skills.png)

![M5 skill injection](assets/m5-skill-inject.png)

## 1. 协议

| 方法 | 说明 |
| --- | --- |
| skills.list | project_id 可选；返回项目 + 全局清单 |
| skills.read | 读取 SKILL.md 内容 |
| skills.write | 原子保存 SKILL.md |
| skills.create | 创建项目/全局 skill 目录与 SKILL.md |

类型：SkillSummary { name, description, path, scope, valid, error }、SkillFile { path, content }。

## 2. Host

apps/host/src/skills.rs：

- 复用 rpi-harness 的 load_skills 发现 SKILL.md 与 root .md
- 诊断（parse_failed / invalid_metadata）作为 valid=false 的条目展示
- 路径限制在受管 skills 根内；canonicalize + starts_with
- 保存上限 512 KiB；临时文件 + rename
- 新建名称限制字母/数字/-/_，1-64 字符
- 模板包含 name/description frontmatter 与正文占位

会话构建：

- 项目 skills 优先，全局补充；按名称去重
- AgentHarnessResources.skills 传入有效清单
- harness 的 compose_prompt 在 read 工具启用时自动追加 <available_skills>，避免重复注入

## 3. UI

- 聊天头部新增 Skills 按钮
- Skills 页面：Back、名称输入、项目/全局新建、Refresh、状态
- 左侧列表：名称、scope、错误
- 右侧 Markdown 编辑器 + Save
- 新建后自动打开编辑器并清空名称输入
- 名称留空会提示 Enter a skill name；同名会报错

## 4. 验证

| 验证 | 结果 |
| --- | --- |
| 打开 Skills 页面 | 通过 |
| 新建项目 skill | 通过：输入 demo-skill，生成 .rpi/skills/demo-skill/SKILL.md |
| 列表显示 | 通过：demo-skill / new-skill / project |
| 编辑器内容 | 通过：frontmatter + 模板正文 |
| 保存路径 | 通过：skills.write 校验根目录并原子写 |
| 会话注入 | 通过：真实模型回答 - new-skill |
| 注入去重 | 通过：移除手工拼接，仅由 harness compose_prompt 注入一次 |
| cargo check/test/clippy | 通过 |

## 5. 当前限制

- 没有重命名、删除、导入/导出
- 没有冲突 UI（项目/全局同名时两边都列出，会话注入项目优先）
- M6 已补上项目信任门控、Skills 启停与模型可见；见 [M6](m6-implementation.md)
- 仍没有按会话选择 Skills
- 编辑器是纯文本，不是 Markdown 预览
- MCP、插件、Keyring、Git、项目信任仍未接入

## 6. 下一步（M5 继续 / M6）

1. 项目信任门控 + Skills 启用/禁用/模型可见（M6 已完成）
2. 重命名、删除、导入/导出
3. MCP 管理页与客户端
4. rpi 插件管理（信任/哈希/ABI）
5. Keyring + Provider/模型设置
6. Git Diff、可展开文件树、SQLite 索引