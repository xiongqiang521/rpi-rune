# M6 实现说明（项目信任 + Skills 状态）

状态：已构建并端到端验证（2026-11-30）。

M6 的第一个切片把“项目资源默认不信任”落到了 Skills：

- 新项目默认 untrusted；旧 projects.json 缺少字段时同样按 untrusted 处理
- untrusted 项目不发现、不加载项目 Skills；只保留全局 Skills
- 右侧项目卡显示 trusted / trust，可一键信任或撤销
- Skills 页面显示 untrusted 横幅和 Trust project 按钮
- 每个 Skill 支持启用/禁用与模型可见性开关
- 切换信任或 Skill 状态会使内存中的会话重建，下一次 prompt 立即使用新状态

![M6 trust](assets/m6-trust.png)

![M6 untrusted](assets/m6-untrusted.png)

![M6 skill state](assets/m6-skill-state.png)

## 1. 协议

| 方法 | 参数 | 结果 |
| --- | --- | --- |
| projects.trust | project_id, trusted | ProjectSummary |
| skills.set_state | project_id?, path, enabled?, model_visible? | SkillState |

新增/变更类型：

- ProjectSummary.trusted: bool（缺省 false）
- SkillSummary.enabled / model_visible（缺省 true）
- SkillState { path, enabled, model_visible }

## 2. Host

项目信任：

- ProjectStore 新增 trusted 字段与 set_trusted，原子写 projects.json
- 信任状态改变前检查是否有运行中的会话；有则拒绝
- 改变后丢弃该项目所有内存 SessionRuntime，释放 JSONL 写入租约
- 下一次 sessions.open 用新信任状态重建 harness

Skills 门控：

- roots() 只在项目 trusted 时加入项目 Skills 根
- active_skills(project_path, trusted, settings) 在 untrusted 时跳过项目根
- skills.read / write / create / set_state 对 untrusted 项目路径返回明确错误
- 全局 Skills 仍然可用，写入全局 Skills 不受项目信任影响

Skill 状态：

- 数据目录 skill-settings.json，按 canonical path 小写键持久化
- enabled=false：完全不进入 AgentHarnessResources
- model_visible=false：设置 Skill.disable_model_invocation，仅隐藏系统提示列表
- 保存为临时文件 + rename
- Skill 内容保存、新建、状态切换后清空内存会话，避免旧资源继续生效

## 3. UI

- 项目卡：trusted/trust 按钮；untrusted 时两行警告
- Skills 页面：untrusted 横幅 + Trust project
- Skill 编辑器头部：Enabled/Disabled、Model on/Model off、Save
- 状态切换后自动重开当前会话，保持聊天历史并应用新资源
- 路径展示去掉 Windows \\?\ 前缀，保证列表与读取路径一致

## 4. 验证

| 验证 | 结果 |
| --- | --- |
| untrusted 会话注入 | 通过：真实模型回答 none |
| UI Trust project | 通过：projects.json 写入 trusted=true |
| trusted 会话注入 | 通过：真实模型回答 demo-skill, new-skill |
| 侧栏撤销信任 | 通过：trusted=false，项目 Skills 立即隐藏 |
| 侧栏重新信任 | 通过：trusted=true |
| Model off | 通过：demo-skill 隐藏，模型只看到 new-skill |
| Enabled off | 通过：两个项目 Skill 都不可见，模型回答 none |
| 会话重建 | 通过：切换信任/状态后 host 重新创建 session |
| 旧 projects.json 兼容 | 通过：缺少 trusted 解析为 false |
| cargo test | 7/7 通过 |
| cargo check / clippy / scripts/check.ps1 | 通过 |

## 5. 当前限制

- 信任粒度是“整个项目”，不能按 Skill/MCP/插件分别授权
- 没有首次打开项目的信任确认弹窗；依赖侧栏与 Skills 横幅提示
- 信任只影响 Skills；MCP、插件尚未接入
- Skill 状态按文件路径持久化；重命名/移动后状态会回到默认
- 没有按会话选择 Skills、没有导入/导出/删除/重命名
- 没有信任签名、哈希校验或项目来源校验

## 6. 下一步（M6 继续）

1. MCP stdio Server 注册、启动、工具发现与管理页
2. 插件信任/哈希/ABI 管理
3. Windows Credential Manager + Provider/模型设置页
4. Git status / Diff 查看器、可展开文件树
5. 首次项目信任确认与按资源授权
6. 会话标题、SQLite 索引、工具卡持久化