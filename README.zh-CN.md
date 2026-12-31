<p align="center">
  <img src="assets/icon-source.png" alt="CodeCauldron 图标" width="112" height="112" />
</p>

<h1 align="center">CodeCauldron 0.0.1</h1>

<p align="center"><strong>本地优先的项目感知编程提示词补全工具</strong></p>

<p align="center">
  <img alt="版本 0.0.1" src="https://img.shields.io/badge/version-0.0.1-C98A2E?style=for-the-badge" />
  <img alt="平台 Windows 10/11 x64" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2B2620?style=for-the-badge" />
  <a href="LICENSE"><img alt="许可证 MIT" src="https://img.shields.io/badge/license-MIT-4B6B52?style=for-the-badge" /></a>
</p>

<p align="center">
  <a href="README.md"><img alt="切换到 English" src="https://img.shields.io/badge/LANGUAGE-English-4B5563?style=for-the-badge" /></a>
  <a href="README.zh-CN.md"><img alt="当前语言：简体中文" src="https://img.shields.io/badge/LANGUAGE-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-C98A2E?style=for-the-badge" /></a>
</p>

CodeCauldron 是一个本地优先的编程提示词补全桌面工具。它只读扫描当前代码项目，把一句简短需求扩展成固定的六段可执行提示词，再通过复制、粘贴级注入、显式确认的本机 Agent 命令或 MCP 交给编程工具。

<p align="center"><a href="#安装与运行">快速开始</a> · <a href="#三步链路">工作流程</a> · <a href="#mcp-配置">MCP 配置</a></p>

<p align="center"><img src="assets/readme-workbench.webp" alt="CodeCauldron 工作台演示，使用示例项目数据" width="100%" /></p>

<p align="center">工作台预览：使用应用内置的演示数据。</p>

<p align="center">
  <img src="assets/readme-workflow.svg" alt="CodeCauldron 工作流：只读项目上下文，六段提示词补全，再通过复制、粘贴级注入、显式确认的 Agent 命令或 MCP 可控交付" width="100%" />
</p>

## 当前交付

- 平台：Windows 10/11 x64。
- 界面：主工作台保持浅色简约，新增透明置顶、深色液态玻璃的独立灵球伴生端；保留必要的字段名、状态与操作结果。
- 版本：0.0.1。
- 许可证：MIT，详见 [LICENSE](LICENSE)。

## 0.0.1 新增

- 灵球伴生端：独立透明置顶窗，收起时为发光液态球，展开后变成液态玻璃卡片；支持项目与模型上下文、快速 / 标准 / 深度火候、拖动、收起、隐藏、顶部栏与托盘召唤。
- 需求回传：灵球可用“只带入”把短句放进工作台，也可用“补全并打开”立即进入生成；`Esc` 收起，关闭后窗口不销毁，再次召唤秒开。
- 市场软降级：GitHub 返回 504、429、403 限流或网络超时时，若本地已有索引，只显示“GitHub 暂时繁忙，继续使用本地 N 条索引”并提供重试，不再用红色错误打断使用。
- 丹方市场秒开：安装包内置 800 个技能仓库、9 个分类的索引快照；打开市场直接读取本地快照，不再等待 GitHub 网络索引。首次进入后在后台并发刷新，手动刷新有 45 秒节流，可在环境变量 `GITHUB_TOKEN` 或 `CODECAULDRON_GITHUB_TOKEN` 中提供令牌提高 GitHub 限额。
- 市场搜索本地优先：搜索框直接查随包索引和本机缓存，并做中英文意图扩展，例如“接口”会同时匹配 API、endpoint、backend、REST；“代码审查”“生图”“小红书”等均立即返回。索引中的 58 条预设说明与 465 条逐条扩展说明合计 523 条详细中文说明，其余 277 条按能力和主题生成具体中文摘要。
- 扫描提速与稳定：文件读取、脱敏、符号抽取和哈希改为最多 16 路并行；本机 3525 个文件、约 66 MB 的真实 React 项目扫描由约 11.6 秒降到约 1.8 秒。扫描文件系统期间不再占用数据库锁，切换项目或打开其他页面不会排队等待扫描。
- 技术栈识别修正：跳过 `.agents`、`.scratch-ref`、`.worktrees`、`.cache` 等工具目录；规范与说明只收录项目根目录的 README、AGENTS、CLAUDE、CONTRIBUTING，以及 `.cursor/rules/**` 和 Copilot 指令，不再把工作树里的 `AGENTS.md` 当成项目规范。旧版本保存的 Markdown 上下文会在打开项目后自动重扫一次。
- Magpie 模型选择修正：模型页每 15 秒自动探测本机 Magpie，检测到后显示完整的 54 个模型；下拉框改为受控状态，选择后立即保存并显示“已设为当前模型”，重复选择会更新同一条 Magpie 配置而不是堆积多条。手动“获取模型”的下拉框也会保持已选模型。
- 丹方快捷选择：工作台按 `Ctrl+K` 打开选择器并直接聚焦搜索，可按名称、说明、触发词与场景筛选，使用上下方向键、Home/End 与 Enter 完成选择，按 `Esc` 关闭。当前生效的自动丹方与默认主丹方可单独关闭，已关闭项会标记并保留在列表中以便重新开启；手动固定与关闭状态会持久保存，生成请求与历史会真正排除已关闭丹方，不只是在界面上隐藏。
- Magpie 接入：模型页自动识别 `http://127.0.0.1:3425/v1`，无需 API Key 读取并列出 54 个模型，点选即保存为当前启用模型；已实测 `/v1/models` 与 `/v1/chat/completions`（返回 200）。
- 技术栈识别修复：扫描优先读取根目录清单；即使文档目录或大目录再多，也不会再把 React + TypeScript 项目误判为 Markdown；无清单时按源码文件多数决定语言；大项目不再被 `.agents` 工作树抢占文件预算，根级关键文件排在最前。
- 丹方市场：GitHub 实时技能索引，按星标排名、九类分用途、中英文作用说明、关键词搜索、打开仓库与一键导入。
- 丹方自动识别与推荐：需求命中已安装丹方时优先调用（例如接口问题优先接口丹方）；未命中时从市场推荐并显示“这个 skill 里面好像有你要的提示词，你可以安装一下。”，安装后自动绑定意图触发词。

## 安装与运行

从源码构建与运行的命令见 [从源码运行与验证](#从源码运行与验证)。

数据默认保存在：

- Windows：`%APPDATA%\com.codecauldron.desktop\codecauldron.db`
- macOS：`~/Library/Application Support/com.codecauldron.desktop/codecauldron.db`
- Linux：`$XDG_DATA_HOME/com.codecauldron.desktop/codecauldron.db` 或 `~/.local/share/com.codecauldron.desktop/codecauldron.db`

可用环境变量 `CODECAULDRON_DATA_DIR` 指向隔离数据目录，桌面程序和 `cc-mcp` 必须使用同一个值。

## 灵球伴生端

- 启动后默认出现在主显示器右下区域，主动避开常见输入法悬浮工具条；也可从顶部“灵球”按钮或系统托盘重新召唤。
- 发光球体只占 132 x 132；展开后为 428 x 304 液态玻璃岛，固定右下锚点向左上生长。
- 卡片头部可拖动；`Esc` 收起，关闭按钮只隐藏窗口，下次召唤即时恢复。
- 输入一句需求后，可“只带入”工作台，也可“补全并打开”直接生成。

## 三步链路

### 1. 项目上下文读取

- 选择、拖入或从最近项目中打开代码目录。
- 只读识别 `package.json`、锁文件、`requirements.txt`、`pyproject.toml`、`go.mod`、`Cargo.toml` 等清单，提取语言、框架、版本、包管理器和常用命令。
- 读取 `AGENTS.md`、`CLAUDE.md`、`.cursor/rules/**`、Copilot 指令、README 与贡献指南摘要。
- 收集 Git 分支、最近提交、脏文件与 diff 摘要；Git 不可用时返回空状态，不阻塞其他扫描。
- 建立轻量文件与符号索引，按需求召回真实路径和原文行号；不运行目标项目代码。
- 上下文卡可查看、编辑和刷新；扫描使用暂存、事务提交和代次快照，文件变化后按 mtime/hash 增量更新。
- 默认跳过 `.git`、`.agents`、`.scratch-ref`、`.claude`、`.codex`、`.worktrees`、`.cache`、`node_modules`、`dist`、`build`、`.next`、`__pycache__` 等目录；敏感路径不读取正文。
- 扫描按“根目录清单优先、普通文件优先于目录”排序；`package.json` 声明 TypeScript 或存在 `tsconfig.json` 时直接判定 TypeScript，无清单时按源码文件多数决定主语言。
- 对密钥赋值、Bearer Token、带凭证 URL 与私钥样式内容做脱敏，并在结果中显示命中类型。

### 2. 一键补全需求

- 输入一句编程需求，固定生成六段：目标、背景与现状、具体要求、约束与边界、验收标准、工作方式。
- 丹方自动识别：接口、美化、报错、生图、测试、数据库、性能、安全、文档等意图扩展同义词后匹配已启用丹方；命中丹方排在默认主丹方之前，作为主要约束写入提示词。
- 丹方快捷选择：`Ctrl+K` 打开命令面板式选择器，输入关键词后按 Enter 固定或关闭丹方；自动命中与默认主丹方可在本次关闭，`重置` 一次恢复全部选择。
- 未命中已安装丹方时，生成完成后从丹方市场缓存索引推荐最多 3 个仓库，提示“这个 skill 里面好像有你要的提示词，你可以安装一下。”，可一键安装并把本次意图关键词绑定为新触发词。
- 快速、标准、深度三档：标准先扩写再补约束；深度执行扩写、挑刺、重写三轮模型流程。
- 没有模型或模型调用失败时，返回本地确定性六段草稿，明确标记为离线结果，不伪造 token 或费用。
- 引用真实文件路径、行号、相关规则和项目命令；用户需求只影响文本与召回，不能改变工具固定的安全约束。
- 四个维度各 0 至 10 分评估目标清晰度、上下文充分度、约束完整度、验收可测性。
- 支持逐段编辑、锁定段落、撤销/重做、术语解释与替换。
- 模型接口支持 OpenAI 兼容、Claude、Gemini、DeepSeek 与本地 Ollama。HTTP 请求由 Rust 发起，不允许凭据出现在 URL 查询参数中，也不跟随跨域重定向。

### 3. 发布对接

- 一键复制完整提示词。
- Windows 粘贴级注入：先校验目标窗口身份，再复制并发送粘贴快捷键，不自动发送回车；不可用或身份变化时降级为复制。
- 本机 Agent：在设置里填写命令，先预览完整命令，再由用户逐次确认后执行；输出在应用内展示，可停止运行。
- 导出：从系统保存对话框导出 Markdown 或 JSON。
- MCP：`cc-mcp.exe` 以 stdio JSON-RPC 运行，只读取已注册项目的最新已提交上下文，提供 `read_project_context` 与 `complete_prompt` 两个工具，不访问密钥，不执行命令，不调用付费模型。

## 丹方与历史

- 内置 14 个编程丹方，默认主丹方为土豆姐 pstack；包含 Matt Pocock、Superpowers、Karpathy 四原则、UI 审美、代码审查与 QA、规格驱动，以及排错、重构、性能、安全、测试、文档、接口等原创摘要。
- 支持本地文件夹与 GitHub 导入。GitHub 导入固定解析出的 40 位提交 SHA，保留来源、修订、许可证与内容哈希；不是把仓库内容冒充原创。多 `SKILL.md` 仓库会在市场推荐安装时按意图词自动选择最匹配的子目录并记入来源。
- 丹方市场随包提供 800 个技能仓库的本地索引，按星标从高到低展示并分为 9 类；58 条预设说明与 465 条逐条扩展说明合计 523 条详细中文说明，其余 277 条按英文描述识别出的能力和主题生成具体中文摘要，英文说明保留仓库原始描述。
- 可启用、停用、排序、删除第三方丹方；多个丹方叠加时，用户手动选择优先于自动匹配，同组按优先级排序。
- 历史保存原话、六段提示词、上下文摘要、丹方、模型标签、耗时与真实用量；支持搜索、筛选、收藏、复用、删除、每次 50 条的“加载更多”、保存为丹方模板与 Markdown/JSON 导出。
- 用量统计只在存在真实模型响应 token 数据时记账。离线生成明确记为 `offline`。

## MCP 配置

先把构建出的 `cc-mcp.exe` 放在长期保留的目录，例如 `D:\Tools\CodeCauldron\`，并至少启动一次桌面程序完成项目登记。MCP 客户端配置示例：

```json
{
  "mcpServers": {
    "codecauldron": {
      "command": "D:\\Tools\\CodeCauldron\\cc-mcp.exe",
      "env": {
        "CODECAULDRON_DATA_DIR": "D:\\CodeCauldronData"
      }
    }
  }
}
```

如果桌面程序使用默认数据目录，可省略 `env`。MCP 只访问该数据库中已登记项目的快照，不接收任意未登记目录。

## 安全边界

- 项目扫描只读，不修改目标项目；CodeCauldron 的写入仅发生在自身数据目录和用户明确选择的导出路径。
- API Key 写入系统凭据库。Windows 使用 Credential Manager，键环服务名为 `com.codecauldron.app`，账号为 provider ID；不会写入 SQLite、设置 JSON、日志或导出。
- 所有 SQL 使用参数化语句。前端没有任意 SQL、任意 shell 或通用文件系统能力。
- 模型输入只包含与需求相关的脱敏片段，不上传整仓；PEM 私钥样式内容有占位替换规则。
- 提示词生成不会自动执行命令、提交代码或发送消息。
- 清理历史、项目、模型与设置时，会尽力删除数据库记录、凭据库条目和导出索引；不承诺物理擦除 SSD、快照或外部备份。

## 从源码运行与验证

要求 Node.js、Rust、Windows C++ 构建工具和 WebView2。

```powershell
npm ci
npm run dev
```

浏览器演示模式：

```text
http://127.0.0.1:1420/?demo=1
```

桌面开发：

```powershell
npm run tauri dev
```

完整构建：

```powershell
npm run build
npm test -- --reporter=dot
cargo test -p cc-core
cargo test -p cc-mcp
cargo test -p codecauldron
cargo check --workspace
npx tauri build --bundles nsis
npx tauri build --bundles msi
cargo build --release -p cc-mcp
```

## 许可证

项目代码采用 MIT 许可证，详见 [LICENSE](LICENSE)。
