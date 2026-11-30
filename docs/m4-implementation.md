# M4 实现说明（项目文件浏览）

状态：**已构建并端到端验证**（2026-11-30）。

M4 的第一个切片补上了“项目管理（文件目录）”：

- Host 新增 files.list / files.read
- UI 右侧文件面板：当前目录列表、面包屑/返回、文件预览
- 路径限制在项目根内，阻止 .. 与符号链接逃逸
- 只读；编辑/保存、文件监听、Git 变更留给下一阶段

![M4 file panel](assets/m4-files.png)

## 1. 协议

| 方法 | 参数 | 结果 |
| --- | --- | --- |
| files.list | project_id, path | FileListing { path, parent, entries } |
| files.read | project_id, path | FileContent { path, text, binary, truncated, size } |

FileEntry：

```
{ "name": "notes.txt", "path": "notes.txt", "is_dir": false }
```

## 2. Host 实现

- 项目路径经 canonicalize 后作为根
- 请求路径先拼到根，再 canonicalize，最后 starts_with(root) 校验
- 拒绝 .. 逃逸、符号链接逃逸、目录穿越
- 列表隐藏 .git / .rpi / target / node_modules 与点文件
- 目录优先、名称不区分大小写排序
- 文件预览上限 256 KiB；超出标记 truncated
- 非 UTF-8 文件标记 binary，text 为 null
- 只读，不修改项目文件

## 3. UI

右侧 Files 面板：

- 顶部 FILES 标题与关闭按钮
- 当前路径（/ 或 src/...）+ 返回上一级
- 文件/目录列表；目录用 ▸ 标记
- 点击目录加载子目录；点击文件读取预览
- 预览区显示路径、大小、truncated 标记与文本内容
- 二进制显示 Binary file
- 头部 Files 按钮可切换面板

## 4. 验证

| 验证 | 结果 |
| --- | --- |
| 根目录列表 | 通过：notes.txt / README.md / tool-card.txt |
| 点击文件预览 | 通过：notes.txt · 21 bytes + alpha beta gamma |
| 隐藏 .rpi | 通过：会话目录未出现在列表 |
| 路径逃逸校验 | 代码路径：canonicalize + starts_with |
| cargo check/test/clippy | 通过 |

## 5. 当前限制

- 扁平目录导航，不是可展开树；每次进入一个目录
- 没有文件监听/自动刷新
- 没有编辑、保存、新建、删除、重命名
- 没有 Git 状态、Diff、提交
- 没有图片/PDF/Markdown 渲染预览；仅文本/二进制提示
- 点文件与 .git/.rpi/target/node_modules 默认隐藏
- 仍无 Keyring/设置页、MCP、插件、Skills、项目信任

## 6. 下一步（M4 继续）

1. 可展开文件树 + 文件监听
2. Git status 与 Diff 查看器
3. Keyring + Provider/模型设置页
4. 项目信任门控
5. MCP / 插件 / Skills 管理页
6. 工具卡持久化、SQLite 索引、会话标题
