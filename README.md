<p align="center">
  <img src="assets/icon-source.png" alt="CodeCauldron logo" width="112" height="112" />
</p>

<h1 align="center">CodeCauldron 0.0.1</h1>

<p align="center"><strong>Local-first project-aware prompt completion for AI coding agents</strong></p>

<p align="center">
  <img alt="Version 0.0.1" src="https://img.shields.io/badge/version-0.0.1-C98A2E?style=for-the-badge" />
  <img alt="Platform Windows 10/11 x64" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-2B2620?style=for-the-badge" />
  <a href="LICENSE"><img alt="License MIT" src="https://img.shields.io/badge/license-MIT-4B6B52?style=for-the-badge" /></a>
</p>

<p align="center">
  <a href="README.md"><img alt="Current language: English" src="https://img.shields.io/badge/LANGUAGE-English-C98A2E?style=for-the-badge" /></a>
  <a href="README.zh-CN.md"><img alt="Switch to 简体中文" src="https://img.shields.io/badge/LANGUAGE-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-4B5563?style=for-the-badge" /></a>
</p>

CodeCauldron is a local-first desktop tool for coding prompts. It scans a project read-only, expands a short coding request into a fixed six-section prompt, and delivers it through copy, paste-level injection, an explicitly confirmed local agent command, or MCP.

<p align="center"><a href="#install-and-run">Get started</a> · <a href="#three-step-workflow">How it works</a> · <a href="#mcp-configuration">MCP setup</a></p>

<p align="center"><img src="assets/readme-workbench.webp" alt="CodeCauldron workbench in demo mode with sample project data" width="100%" /></p>

<p align="center">Workbench preview using the built-in demo.</p>

<p align="center">
  <img src="assets/readme-workflow.svg" alt="CodeCauldron workflow: read-only project context, six-section prompt completion, and controlled delivery by copy, paste-level injection, explicitly confirmed local agent command, or MCP" width="100%" />
</p>

## Current delivery

- Platform: Windows 10/11 x64.
- UI: the workbench stays light and minimal, with a separate transparent, always-on-top liquid-glass Orb companion; functional labels, state, and operation results remain.
- Version: 0.0.1.
- License: MIT; see [LICENSE](LICENSE).

## New in 0.0.1

- Orb companion: a separate transparent always-on-top window that collapses to a luminous liquid sphere and expands into a liquid-glass card. It exposes project and model context, quick / standard / deep heat, dragging, collapse, hide, and top-bar or tray summon.
- Request handoff: "Bring in" places the short request into the workbench; "Complete and open" starts generation immediately. `Esc` collapses the Orb, and hiding keeps the WebView alive for instant reopening.
- Market soft fallback: on GitHub HTTP 504, 429, 403 rate limits, or network timeouts, an existing local index stays usable behind a neutral "GitHub is busy. Continuing with N local entries." notice with a Retry action.
- Instant skill market: the installer ships an index snapshot with 800 skill repositories in nine categories. Opening the market reads the local snapshot instead of waiting for GitHub. A concurrent background refresh runs after the first paint, manual refreshes are throttled to 45 seconds, and `GITHUB_TOKEN` or `CODECAULDRON_GITHUB_TOKEN` can raise GitHub's limit.
- Local-first market search: the search box queries the bundled index and local cache immediately, with bilingual intent expansion. For example, `接口` also matches API, endpoint, backend and REST; `代码审查`, `生图` and `小红书` return without a network round trip. The 58 preset entries plus 465 item-level explanations provide 523 detailed Chinese explanations; the remaining 277 entries get capability-based Chinese summaries.
- Faster, steadier scanning: file reads, redaction, symbol extraction and hashing run on up to 16 parallel workers. On this machine, a real React project with 3,525 files and about 66 MB dropped from about 11.6 seconds to about 1.8 seconds. The database lock is released during filesystem work, so switching projects or opening other pages no longer queues behind a scan.
- Correct stack detection and rules: tool directories such as `.agents`, `.scratch-ref`, `.worktrees` and `.cache` are skipped. Rules and documentation include only root-level README, AGENTS, CLAUDE and CONTRIBUTING files plus `.cursor/rules/**` and Copilot instructions, so worktree `AGENTS.md` files are no longer presented as project rules. Contexts saved by older versions with a Markdown misdetection are rescanned automatically once.
- Reliable Magpie selection: the Models view probes local Magpie every 15 seconds and lists all 54 models. The selector is controlled, saves immediately, and shows "Set as the current model". Selecting again updates the existing Magpie provider instead of creating duplicates. The manual "Fetch models" selector also keeps the selected model.
- Fast recipe selection: press `Ctrl+K` in the workbench to open the selector with search focused. Search names, descriptions, triggers and scenarios; move with Up/Down or Home/End; toggle with Enter; close with Esc. Automatic matches and the default recipe can be turned off for the run, remain in the list with an Off badge for quick restoration, and persist across restarts. Excluded recipes are removed from generation requests and saved history rather than hidden only in the interface.
- Magpie integration: the Models view auto-detects `http://127.0.0.1:3425/v1`, reads and lists 54 models without an API key, and saves the selected model as the active provider. `/v1/models` and `/v1/chat/completions` were both exercised (HTTP 200).
- Tech stack detection fixes: the scanner reads root manifests first, no longer mislabels a React + TypeScript project as Markdown because of document folders, picks the majority source language when no manifest exists, and stops `.agents` worktrees from consuming the file budget. Root key files now rank first.
- Skill market: live GitHub skill index ranked by stars, grouped into nine categories, with Chinese and English explanations, keyword search, open-repository, and one-click import.
- Automatic recipe matching and recommendations: matching installed recipes now run before the default recipe (an API problem prefers the API recipe). When nothing matches, the app recommends market skills with "This skill looks like it has the prompt you need. You can install it." and binds intent triggers after installation.

## Install and run

Build from source with the commands in [Build from source](#build-from-source).

Application data defaults to:

- Windows: `%APPDATA%\com.codecauldron.desktop\codecauldron.db`
- macOS: `~/Library/Application Support/com.codecauldron.desktop/codecauldron.db`
- Linux: `$XDG_DATA_HOME/com.codecauldron.desktop/codecauldron.db` or `~/.local/share/com.codecauldron.desktop/codecauldron.db`

Set `CODECAULDRON_DATA_DIR` to use an isolated data directory. The desktop app and `cc-mcp` must use the same value.

## Orb companion

- Starts at the lower-right of the primary display with clearance for common floating input-method bars; the top-bar "Orb" button and tray item summon it again.
- The luminous sphere occupies 132 x 132; the expanded liquid-glass island is 428 x 304 and grows up-left from a fixed lower-right anchor.
- Drag from the card header; `Esc` collapses; the close button only hides the WebView so the next summon is immediate.
- Bring a request into the workbench or complete and open it immediately.

## Three-step workflow

### 1. Read project context

- Select, drop, or reopen one of the ten recent project folders.
- Detect languages, frameworks, versions, package managers, and common commands from manifests and lock files.
- Read summaries of repository rule files, Git branch, recent commits, dirty files, and diff summaries.
- Build a local file and symbol index and rank real paths for each request.
- Expose an editable context card. Scans use staging, one transactional commit, generation snapshots, and incremental updates.
- Skip dependency/build folders, agent scratch/worktree folders and sensitive paths, including `.agents`, `.scratch-ref`, `.claude`, `.codex`, `.worktrees` and `.cache`. Redact secret assignments, bearer tokens, credential-bearing URLs, and private-key-shaped blocks.
- Scan root manifests and shallow files first; `typescript` in `package.json` or a `tsconfig.json` implies TypeScript, and without a manifest the majority source language wins.

### 2. Complete one short request

- Produce the fixed sections Goal, Background and Current State, Requirements, Constraints and Boundaries, Acceptance Criteria, and Working Agreement.
- Automatic recipe matching expands intents (API, UI, image generation, bugs, tests, database, performance, security, docs and more) and places matched recipes ahead of the default recipe in the generated prompt.
- Fast recipe selection: use `Ctrl+K`, search a name or trigger, and press Enter to pin or switch off a recipe. Automatic matches and the default recipe can be disabled for the run; Reset restores every choice.
- When no installed recipe matches, the app recommends up to three repositories from the cached market index after generation, saying "This skill looks like it has the prompt you need. You can install it.", with one-click install that binds the intent keywords as triggers.
- Quick, standard, and deep modes change the model workflow. With no available model, a deterministic offline draft is returned and labeled `offline`; token and cost figures are never fabricated.
- Cite real paths, line ranges, repository rules, and project commands.
- Score goal clarity, context sufficiency, constraint completeness, and acceptance testability from 0 to 10 each.
- Support section editing, section locking, undo/redo, coding glossary explanations, and replacements.
- Supported gateway families: OpenAI-compatible, Claude, Gemini, DeepSeek, and local Ollama. Model traffic runs in Rust with no automatic cross-origin redirects and no credentials in query strings.

### 3. Deliver the prompt

- Copy the full prompt.
- On Windows, validate the foreground target identity and perform a paste-level injection without an automatic Enter key. Fall back to clipboard copy when injection is unavailable or the target changed.
- Preview an exact local agent command, require explicit per-run confirmation, show streamed output, and allow the user to stop the process.
- Export Markdown or JSON through the system save dialog.
- Run `cc-mcp.exe` as a stdio JSON-RPC server with `read_project_context` and `complete_prompt`. It reads only committed snapshots of registered projects, never accesses API keys, runs commands, or calls paid models.

## Recipes and history

- Fourteen built-in coding recipes, with the Poteto pstack methodology as the default.
- Local-folder and GitHub imports. GitHub imports pin the resolved 40-character commit SHA and retain source, revision, license, and content hash. Repositories with multiple `SKILL.md` files are resolved by choosing the nested skill that best matches the intent keywords.
- The skill market ships an 800-repository local index ordered by stars in nine categories. The 58 preset entries plus 465 item-level explanations provide 523 detailed Chinese explanations; the remaining 277 get capability-based Chinese summaries derived from their English descriptions, which remain verbatim.
- Enable, disable, reorder, and remove third-party recipes. Manually selected recipes precede automatic matches; priority breaks ties within each group.
- History stores the original request, six sections, context summary, selected recipes, model label, duration, and only real usage data.
- Search, filter, favorite, reuse, delete, load 50-item pages, save a generation as a recipe template, and export Markdown or JSON.

## MCP configuration

Keep the built `cc-mcp.exe` in a permanent directory, for example `D:\Tools\CodeCauldron\`, and start the desktop app at least once so a project is registered.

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

Omit `env` when the desktop app uses its default data directory. The MCP server only accepts projects already registered in that database.

## Security boundaries

- Project scanning is read-only. CodeCauldron writes only to its own data directory and a user-selected export destination.
- API keys use the operating-system credential store. On Windows the keyring service is `com.codecauldron.app`, and the account is the provider ID. Keys are never stored in SQLite, settings JSON, logs, or exports.
- SQL is parameterized. The frontend has no arbitrary SQL, shell, or general filesystem capability.
- Only related redacted project fragments are sent to a configured model. An entire repository is not uploaded by default.
- Prompt generation does not automatically execute commands, commit code, or send messages.
- Clearing user data removes database records, vault entries, and local export references. It does not promise physical erasure from SSDs, snapshots, or external backups.

## Build from source

Requirements: Node.js, Rust, Windows C++ build tools, and WebView2.

```powershell
npm ci
npm run dev
```

Open `http://127.0.0.1:1420/?demo=1` for the browser demo.

```powershell
npm run tauri dev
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

## License

Project code is MIT licensed; see [LICENSE](LICENSE).
