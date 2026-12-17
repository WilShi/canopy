# <img src="docs/assets/logo.svg" width="34" alt="Canopy logo"> Canopy

**对你的 Mac 说话。** 一个用 Rust 写的开源「实时电脑操作」实现 —— 灵感来自 [OpenAI 的 Skydive](https://openai.com/index/meet-skydive/)，但做成了单文件二进制、一套很小的命令语言，以及任何 agent 都能接入的 MCP server。

[![CI](https://github.com/WilShi/canopy/actions/workflows/ci.yml/badge.svg)](https://github.com/WilShi/canopy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.78%2B-orange.svg)](Cargo.toml)
[![Tests](https://img.shields.io/badge/tests-85%20offline-informational.svg)](#验证)

**截图 → 规划 → 执行 → 再截图**，一轮一轮来。简单命令完全不经过模型；有风险的动作要过一道确定性闸门。全程流式：模型还在写第二行，第一个点击就已经落下去了。

<sub>[English](README.md) · 简体中文</sub>

![一次真实的 Canopy 运行：qwen4-max 的视觉循环](docs/assets/terminal-run.png)

<sub>2026-12-16 的真实运行 — qwen4-max 看着页面，点输入框、打 “hello canopy”、点 Submit、读到确认文字、报 done。全程 6.54 秒。完整证据：[docs/verification.md](docs/verification.md)。</sub>

---

## 目录

- [它是什么](#它是什么) · [为什么又写一个？](#为什么又写一个) · [截图](#截图) · [界面](#界面canopy-ui) · [语音输入](#语音输入) · [平台与本地模型](#平台与本地模型) ·
  [快速开始](#快速开始) · [子命令](#子命令) · [命令语言](#命令语言) ·
  [工作原理](#工作原理) · [安全](#安全) · [MCP](#mcp让别的-agent-驱动-canopy) ·
  [验证](#验证) · [局限](#局限) · [Roadmap](#roadmap) · [开发](#开发) · [FAQ](#faq) ·
  [致谢](#致谢) · [License](#license)

> **0.2.0 新增** —— 小巧的悬浮条：`canopy ui` 在屏幕底部停一条 560 pt 的 Skydive 式浮条。[去看看 →](#界面canopy-ui)
>
> **0.2.1 新增** —— 模型现在知道 Canopy 自己的设置、命令和快捷键（可以问它怎么改模型）；浮条修了实测里发现的交互问题：任务完成后焦点回到输入框、切过 App 后第一次点击不再被吞、watch 面板截图会刷新、没配 API key 会有提示。
>
> **0.2.2 新增** —— 一堆可调的延迟/成本开关：`model.thinking`（默认 `low`）、`screenshot_width`（默认 1024）、`model.max_tokens` 512、self-knowledge 只在相关时注入、更紧的输出约束、更多 fast path；完整[配置参考](docs/configuration.md)。
>
> **0.13.0 新增** —— 首次使用体验：浮条加 **Edit 菜单**（⌘C / ⌘V / ⌘A / ⌘Z 输入框里正常了，不再 beep）；**首次权限引导**（缺屏幕录制/辅助功能时浮条显示设置面板 + 「打开设置」，点运行也会直接打开缺的权限）；默认 policy 改为 **auto**（不再每步确认，设置里可切回 review）；app 用**稳定的 designated requirement** 签名，以后重装不再丢 TCC 授权。
>
> **0.12.1** —— 修：从 Dock 退出 bar（Quit AppleEvent）现在会把后台 UI server 一起关掉。
>
> **0.12.0 新增** —— 最后几个小项：**partial 早动作**（语音说到一半、安全 fast-path 已命中就立即执行）、**MCP over HTTP**（`canopy mcp --http 8797 [--token …]`，9 个工具，Bearer 鉴权）、**SKILL.md** + `plugin/install_plugin.sh`（Claude Code / Codex）、真正的 **Canopy.app + DMG**（`scripts/package_app.sh`：launcher、AppIcon.icns、ad-hoc 签名）。还修了 README 里那份旧蓝紫渐变 `logo.svg`（换回 ink logo）。
>
> **0.11.0 新增** —— 对齐补齐：**`shell "命令"`**（sh -c，20 秒超时，review 会先问）、**`highlight X Y [文字]`**（屏幕上的瞬时圆环 + 标签 overlay）、**长上下文预算**（`context_budget_tokens` 默认 60k，历史 30 步 / 3 张截图，超了丢最旧）、**连续屏幕监听**（`watch_interval_ms` + `watch_instruction`）、设置页保存的 key 走 **macOS Keychain**、还有 `canopy history --search`。
>
> **0.10.0 新增** —— 体验补强：**流式语音**（说话时浮条输入框里实时出 partial 转录，说完填最终文本），**`voice.auto_send` 默认改为 true**（说完就跑），**持久化历史**（`history.jsonl` 重启不丢，dashboard 恢复最近任务，`canopy history` 可查），以及对问题/闲聊的 prompt 规则（直接 `done <回答>`，不乱点）。
>
> **0.9.0 新增** —— 对标 MiniSkydive 后的「效果」补强：最近 2 步历史现在会**带上当时的截图**（`history_images`，默认 2），模型可对比动作前后；**反思裁判（decider）默认开启**；`screenshot_width` 回到默认 **1024**（要快可设 720）；prompt 补上「看落点 / 对比旧图」规则。
>
> **0.8.0 新增** —— **界面语言切换**：设置页新增「界面语言」选择（`自动` / `English` / `中文`，配置项 `ui_language`），浮条、dashboard、设置页全都跟随。**语音回复**：`voice.speak`（默认开）——任务结束后用系统语音念出 summary，真正的语音回复而不只是文字。另修复：旧的叶子/蓝紫 favicon、一个 `macОS` 错字。
>
> **0.7.0 新增** —— 速度与打断：截图默认改为 **720 px** 且 JPEG 直出（省掉 PNG 往返）；语音**静音自动停**（`voice.silence_ms`，默认 1200）；**鼠标一动，下一步前暂停**（`pointer_interrupt`，默认开）；`scripts/bench.py` 延迟记分卡。
>
> **0.6.0 新增** —— **设置页**：点浮条里的 ⚙（或打开 `/settings`），用表单改模型、语音、policy、decider、隐私设置——保存到 `config.toml`，不用重启。新的墨黑纸感 logo、**Dock 图标** + 应用菜单（⌘, 设置 · ⌘Q 退出）、浮条里的 ⚙ / ⏻ 按钮，退出时连 UI server 一起停。
>
> **0.5.0 新增** —— **辅助功能元素树**（`--ax`：role、label、中心坐标，模型可直接点中心）、可选的**决策模型**（`--decider`：每轮后用一个便宜模型判断“目标完成了吗”）、**按 App 的 notes**（`app_notes`）和 **private apps 护栏**（`private_apps`）。62 个测试。
>
> **0.4.0 新增** —— Linux (X11) 和 Windows 平台后端（实验性，已做编译检查）；`canopy setup` / `canopy providers` 预设（OpenAI、DashScope、OpenRouter、Ollama、LM Studio、vLLM）；本地模型文档。
>
> **0.3.0 新增** —— **语音输入**：浮条的 🎤 按钮（或 ⌥⇧Space）录一段 → 你配置的语音识别模型转写（Whisper 兼容 `/audio/transcriptions`，或 Qwen3-ASR-Flash 的 `input_audio`）→ 文字填进目标框。见[语音输入](#语音输入) 和 [与 Freefall 的对比](docs/comparison.md)。

## 它是什么

Canopy 让模型**看你的屏幕、用你的 Mac**，你在旁边看着：

- **看**：一张缩小的截图（默认 1024×666，见 `screenshot_width`）、前台 App、可选的一行辅助功能摘要，以及最近 2 步历史的截图
- **规划**：模型用几行纯文本回答 —— `click 512 318`、`type "hello"`、`done`
- **动手**：真正的 CGEvent 鼠标键盘、`open_app`、`open_url`、`say`
- **循环**：每轮结束重新截图、和上一张比指纹，`SCREEN CHANGED` / `SCREEN UNCHANGED` 写回下一轮提示
- **停**：`done`、`fail`、`max_steps`、取消，或者你拒绝了有风险的动作

全部是一个 Rust 二进制。没有 Electron app、没有 Python venv、没有 Swift target。它有三个面：CLI、**桌面窗口**（`canopy ui`）、**stdio MCP server** —— 你可以自己打字下目标、看着屏幕，也可以让任何 agent（DeepSeek Harness、Claude Code、Codex、Cursor…）来调它。

## 为什么又写一个？

Skydive 的速度来自 OpenAI 的私有栈：把整块桌面的**实时视频流**加麦克风音频直接灌进模型。公开 API 买不到这条通道 —— Skydive 发布 48 小时内冒出来的那批开源复刻（[Freefall](https://github.com/walidboulanouar/freefall)、[localdive](https://github.com/EschatiaLabs/localdive)、[Opensky](https://github.com/saadkamal/opensky)、[OpenSky](https://github.com/icodehq/opensky)）不约而同得出同一个结论，然后不约而同做成了同一套东西：

1. 按需观察（每轮一张截图）
2. **简单请求根本不观察**（本地意图路由）
3. 规划按**一行一条命令**流式输出，写完一行就执行一行
4. 每个动作前面放一道**确定性安全闸门**

Canopy 就是这套架构的 Rust 版。它不承诺 Skydive 的速度，它提供的是一份干净、可审计、依赖极少的实现：终端能用，也能接进任意 MCP 客户端。

| | Canopy | Swift/Python 桌面克隆 | Skydive |
|---|---|---|---|
| 形态 | 单二进制：CLI + stdio MCP server | app + runtime | ChatGPT 桌面 App |
| 无屏幕也能跑全引擎测试 | ✅ | 一般没有 | — |
| 平台 | macOS（v0.1） | macOS | macOS |
| 连续视频 / 实时音频 | ❌（公开 API 没有） | ❌ | ✅ |
| 不走模型的快路径 | ✅ 中英双语 | ✅ | n/a |
| 安全闸门 | 确定性分类器 + 确认队列 | 各有不同 | 厂商安全栈 |
| 许可 | MIT | MIT / Apache-2.0 | 闭源 |

这些项目具体怎么做的、我抄了哪几条，见 [docs/design-notes.md](docs/design-notes.md)。

## 截图

| | |
|---|---|
| ![架构图](docs/assets/architecture.png) | ![沙盒测试页](docs/assets/sandbox.png) |
| **一张图看完整循环。** 先走 IntentRouter；没命中才 observe → LLM 流 → 闸门 → 执行 → 再看。 | **端到端沙盒页。** 一个本地页面，六项输入任务；页面用 `fetch()` 记录每个事件，成功与否用数据断言，不靠截图猜。 |
| ![canopy doctor](docs/assets/doctor.png) | ![终端运行记录](docs/assets/terminal-run.png) |
| **`canopy doctor`** —— 一开始该跑的权限与环境体检。 | **一次真实的视觉模型运行。** qwen4-max，2 步，6.54 秒。 |

这些截图都没有本地个人信息：终端图是用脱敏文本渲染的 HTML，沙盒页面是本地文件；真机测试也用的是全新的 Chrome 临时 profile、窗口放在 (0,0) —— 细节见 [docs/verification.md](docs/verification.md)。

## 界面：canopy ui

`canopy ui` 是 Skydive 那种**小而轻**的界面：屏幕底部居中一条 **560 pt 宽的悬浮条** —— 没有 dashboard、
没有浏览器标签页、没有窗口边框。你不叫它，它就不占地方。

![Canopy 浮条 —— 空闲](docs/assets/bar-idle.png)

```bash
canopy ui              # 本地 server + 浮条（⌃⌥Space 显示/隐藏）
canopy ui --no-open    # 只起服务、打印 URL
canopy ui --dashboard  # 全页 dashboard（可选，Chrome app 窗口）
```

![Canopy 浮条 —— 等你确认](docs/assets/bar-confirm.png)

- **打字下目标，按 ↵。** 干活时它仍只有一行：当前步骤 + 最后一个动作；`■` 停止。`▾` 展开一个
  小「watch」面板（截图 + 活动流），你不点它就不会变大。
- **有风险的动作会停在浮条上。** 浮条长出琥珀色一条：确切的命令、风险、**Deny** / **Approve**。
  你不点，什么都不会发生；`Esc` 拒绝，`⌘↵` 批准。
- **⌃⌥Space** 随时显示/隐藏浮条。**Dock 图标**的菜单里有 Settings…（⌘,）、Show/Hide、Quit Canopy（⌘Q）；菜单栏也有一个小项，但 macOS 菜单栏放不下时会隐藏。
- 浮条是无边框、置顶的 AppKit 面板（不抢焦点，可以拖）。它按内容自动改高度，底边不动。
- **可以问它关于自己**：system prompt 里带了一段 `About Canopy`（当前模型/策略/配置文件路径、怎么改、命令、快捷键、限制）——问「怎么改模型」它会直接答，不会去翻不存在的设置页。
- 安全级别就是启动时给的：`--policy auto`（默认）、`review`、`dry_run`（如 `canopy ui --policy review`）。
- 还没编译原生浮条时，`canopy ui` 会退回到 dashboard 页面；编译：`bash scripts/build_bar.sh`
  （用 `clang`，不需要 Swift 工具链）。

可选的 dashboard（`canopy ui --dashboard`）是原来的大页面，细节见 [docs/ui.md](docs/ui.md)：

![Canopy dashboard](docs/assets/ui-done.png)

### 工作原理

`canopy ui` 起本地 HTTP server（与 dashboard 同一套 API：`/api/state`、`/api/run`、`/api/confirm`、
`/api/stop`、`/api/screen.jpg`），然后带着 URL 启动 `canopy-bar`。浮条是一个约 76 KB 的
Objective-C 程序：`NSPanel` + 指向 `/bar` 的 `WKWebView`，只有一个内嵌 HTML 页（无外部资源，
只绑 `127.0.0.1`）。

```
canopy ui
  ├─ UiState (Arc<Mutex>) ── 任务、事件、截图快照、ConfirmSlot、CancelFlag
  ├─ tiny_http on 127.0.0.1:random ── /bar、/（dashboard）、/api/*
  └─ canopy-bar http://127.0.0.1:PORT/bar  ── 560pt NSPanel + WKWebView，⌃⌥Space 热键
```

## 设置

所有设置都可以在本地设置页里改：点浮条的 **⚙** 按钮、dashboard 上的 **Settings** 链接，或直接打开
`http://127.0.0.1:PORT/settings`。改完按 **Save changes**（⌘S）。

![Canopy 设置页](docs/assets/settings.png)

- **Model** —— base URL、模型 id、API key、thinking / detail / max tokens / timeout / temperature，
  还有一键 provider preset（DashScope、OpenAI、OpenRouter、Ollama、LM Studio、vLLM、custom）。
- **Voice** —— API 形态（transcribe / chat）、model、base URL、key、language、秒数、auto-send、自定义录音命令。
- **Behavior** —— policy、max steps、截图宽度、history、self-knowledge、accessibility 元素树、
  decision model 及其 model/base URL/max tokens。
- **Privacy & app notes** —— private apps、app notes、risky phrases、dangerous key combos。

保存会写 `config.toml`，下一个任务生效，不用重启。API key 只有你新输入时才会写入文件；来自环境变量的
key 不会被复制到磁盘。页面无外部资源，走的是同一个 localhost API（`GET /api/config`、`POST /api/config`）。

## 语音输入

`canopy ui` 的浮条里有一个 **🎤 按钮**（全局快捷键 **⌥⇧Space**）：录一段 → 用你配置的语音识别模型
转写成文字 → 填进目标框 → 直接开跑（`voice.auto_send`，默认 true）。说话时输入框会实时显示 partial 转录。`canopy talk` 是同一套流程的终端循环。

语音识别模型和规划模型分开配置：

```toml
[voice]
api = "transcribe"        # transcribe = OpenAI 兼容的 /audio/transcriptions
model = "whisper-1"       # whisper-1 · Groq whisper-large-v3 · 本地 whisper.cpp server
base_url = "https://api.openai.com/v1"
api_key = ""              # 留空则回退到规划模型的 key
language = "zh"           # 可选 ISO 639-1 提示；留空 = 自动检测
seconds = 8               # 录音时长
auto_send = true          # 转写完立即执行（0.10.0 起默认）
record_command = ""       # 自定义录音命令，%s = 输出路径；留空 = ffmpeg avfoundation
```

用 DashScope 的 **Qwen3-ASR-Flash**（不需要单独的 Whisper 端点）：

```toml
[voice]
api = "chat"
model = "qwen3-asr-flash"
base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1"
api_key = "sk-..."        # 或 CANOPY_VOICE_API_KEY
```

`transcribe` 走 multipart → `/audio/transcriptions`（OpenAI、Groq、whisper.cpp…）；
`chat` 把音频作为 `input_audio` 发给 `/chat/completions`（Qwen3-ASR-Flash、qwen omni）。
麦克风权限属于运行 `canopy ui` 的那个 App（你的终端）。环境变量：
`CANOPY_VOICE_API`、`CANOPY_VOICE_MODEL`、`CANOPY_VOICE_BASE_URL`、`CANOPY_VOICE_API_KEY`、
`CANOPY_VOICE_LANGUAGE`、`CANOPY_VOICE_SECONDS`、`CANOPY_VOICE_AUTO_SEND`。

全部字段与配方见 [docs/configuration.md](docs/configuration.md#voice)。

## 快速开始

需要：macOS 14+、Rust **1.78+**、Xcode Command Line Tools。引擎和 MCP server 在其它平台也能编译，只有平台层是 macOS。

```bash
git clone https://github.com/WilShi/canopy && cd canopy
cargo build --release
./target/release/canopy doctor
```

`canopy doctor` 会告诉你缺什么。需要去 **系统设置 → 隐私与安全性** 给两个权限：

- **屏幕录制** —— `screencapture` 要用
- **辅助功能** —— 合成鼠标/键盘输入要用

然后：

```bash
# 1. 配置文件：~/Library/Application Support/canopy/config.toml
./target/release/canopy config --init

# 2. 配一个模型：任何支持视觉的 OpenAI 兼容接口
export CANOPY_API_KEY=sk-...
export CANOPY_MODEL=gpt-5.2                       # 可选
export CANOPY_BASE_URL=https://api.openai.com/v1  # 或 DashScope / OpenRouter / Ollama / LM Studio

# 3. 看一眼（不需要 key）
./target/release/canopy observe --out /tmp/screen.jpg

# 4. 干点活
./target/release/canopy run "打开日历，看看下午三点有没有会"
```

想要浮条？`./target/release/canopy ui`（先 `bash scripts/build_bar.sh`）。

安装到 PATH：`cargo install --path crates/canopy-cli`。也可以在 [Releases](https://github.com/WilShi/canopy/releases) 下载 macOS arm64 预编译包。

> 这次验证用的是 **qwen4-max**（DashScope 的 OpenAI 兼容端点）。任何支持 `image_url` 内容、流式返回
> `choices[].delta.content` 的视觉模型都应该能用。

## 子命令

| 命令 | 作用 |
|---|---|
| `canopy run "<目标>"` | 截图 → 规划 → 执行，循环到 `done` |
| `canopy observe --out f.jpg` | 截屏并打印尺寸 / 前台 App / 指纹 |
| `canopy act "click 120 240" "key enter"` | 显式命令逐条过闸门 |
| `canopy talk` | 语音循环：录音 → Whisper 兼容转写 → 执行 |
| `canopy mcp` | 启动 stdio MCP server |
| `canopy ui` | 小巧悬浮条：目标输入、一行进度、确认卡片（`--dashboard` 是大页面） |
| `canopy doctor` | 权限与环境体检 |
| `canopy config [--init]` | 打印生效配置（key 脱敏）/ 写一份初始配置 |
| `canopy demo` | 离线脚本演示（不联网、不碰屏幕） |

全局参数：`--model`、`--base-url`、`--policy dry_run|review|auto`、`--max-steps N`、
`--thinking auto|off|low|high|xhigh`、`--screenshot-width N`、`--ax`（辅助功能元素树）、`--decider`（决策模型）、`--config PATH`。

`canopy run --show-stream` 会打印每一行计划、闸门判定和每次观察 —— 就是上面那张截图的样子。

## 历史

每个完成的任务都会追加到 `config.toml` 旁边的 `history.jsonl`（macOS 上是
`~/Library/Application Support/canopy/history.jsonl`）。重启 UI 后 dashboard 的 RECENT 仍然能看到。终端里：

```bash
canopy history            # 最近 15 条（最新在前）
canopy history --limit 50
```

## Canopy.app 与 DMG

`bash scripts/package_app.sh` 会用 release 二进制（`canopy-cli`、`canopy-bar`、`canopy-overlay`、
`AppIcon.icns` 和一个 launcher）组装 `dist/Canopy.app`，并生成拖到 Applications 的 DMG：
`dist/Canopy-<version>-macOS-arm64.dmg`。双击 Canopy.app 会在随机本地端口启动 `canopy ui` 并显示浮条。
只有 ad-hoc 签名——首次启动被 Gatekeeper 拦住时右键 → 打开。

## 配置

每个开关都能用命令行参数、环境变量或 TOML 配置文件设置（优先级：命令行 > 环境变量 >
`~/Library/Application Support/canopy/config.toml` > 默认值）。`canopy config --init` 生成初始配置，
`canopy config` 打印生效配置。

完整参考：[docs/configuration.md](docs/configuration.md)。影响速度的几项：

| 设置 | 默认 | 效果 |
|---|---|---|
| `model.thinking` | `low` | `auto` / `off` / `low` / `high` / `xhigh` —— qwen4-max 同一轮：auto 3.65 s → low 2.33 s → off 2.10 s |
| `screenshot_width` | `1024` | image tokens：1440 → 1307 · **1024（默认）→ 674** · 720 → 332 |
| `model.max_tokens` | `512` | 一次规划调用的输出上限 |
| `history_steps` | `6` | 提示词里保留的上一轮数量（仅文字） |
| `history_images` | `2` | 最近几步历史同时附带当时的截图 |
| `self_knowledge` | `auto` | 只在问 Canopy 自身时才注入 About-Canopy 块（可用 `always` / `never`） |
| `model.detail` | `low` | 图片 detail 提示（low / high / auto） |

```bash
canopy --thinking off --screenshot-width 720 run "…"    # 最快
canopy --thinking high --screenshot-width 1440 run "…"  # 最准
```

## 平台与本地模型

| 系统 | 后端 | 状态 |
|---|---|---|
| **macOS 14+** | screencapture + enigo (CGEvent) + JXA + `say` | 参考后端，端到端实测过 |
| **Linux (X11)** | `xdotool` 输入；`scrot` / ImageMagick `import` / `gnome-screenshot` / `grim` 截图；`xdg-open`；`spd-say` | 已过编译检查；实验性，还没有桌面 CI |
| **Windows 10+** | PowerShell + System.Drawing 截图；user32 `SetCursorPos` / `mouse_event` / `keybd_event`；剪贴板 + SendKeys 输入文字 | 已过编译检查；实验性，还没有桌面 CI |

Linux：`sudo apt install xdotool scrot imagemagick`（Wayland 用 `grim` 或 `gnome-screenshot`）。
Windows 只需要系统自带的 PowerShell。浮条 UI 目前仅 macOS（AppKit）；Linux/Windows 用 CLI 和 MCP。

### 本地模型与供应商预设

一切都是 OpenAI 兼容的，所以本地服务器只是换一个 `base_url`：

```bash
canopy providers                              # 看预设
canopy setup --provider ollama --model qwen3-vl:8b --yes
canopy setup --provider lmstudio --yes         # http://localhost:1234/v1
canopy setup --provider vllm --model my-model --yes
canopy setup --provider dashscope              # qwen4-max
canopy setup --provider openrouter --model openrouter/auto
```

预设：`dashscope`、`openai`、`openrouter`、`ollama`（localhost:11434）、`lmstudio`（localhost:1234）、
`vllm`（localhost:8000）、`custom`。`canopy setup` 不给参数时会交互式问 model/base_url/key（`--yes` 用默认）；
已有 config.toml 会备份成 `.bak`。本地预设不需要 API key。全本地语音：把 `voice.base_url` 指到本地
whisper.cpp server —— 见 [docs/configuration.md](docs/configuration.md#speech-to-text-providers)。

## 命令语言

计划就是纯文本，**一行一条命令**。解析器会去掉代码围栏和列表编号、忽略散文、遇到畸形命令拒绝瞎猜。

```text
click 512 318 [left|right|middle]
double_click 512 318
move 400 300
drag 100 100 400 300
scroll down [amount]          # up | down | left | right
type "some text"
key cmd+space                 # cmd | ctrl | alt | shift + 一个键
wait 500ms
open_app Safari
open_url https://example.com
say "all done"
shell "ls -la"                # sh -c，20 秒超时；review 模式会先确认
highlight 512 318 "点这里"     # 屏幕上的瞬时圆环 + 标签
done <一句话总结>
fail <原因>
```

坐标是你**看到的那张截图**里的像素坐标。每轮会附当前截图 + 最近 `history_images`（默认 3）步的历史截图，方便对比前后；更早的步只用文字（`SCREEN CHANGED` / `SCREEN UNCHANGED`）概括。平台层负责把它映射回屏幕点坐标。

## 工作原理

```
目标 → IntentRouter（不调模型、不截图） ──命中──▶ 闸门 → 执行
         │ 未命中
         ▼
   observe（screencapture → sips → JPEG data URL + 前台 App + 指纹）
         ▼
   LLM 流式输出 ── 行一批完整 ──▶ 解析 → 闸门 → 要不要确认 → 执行 → 记日志
         ▼
   新截图 → 变没变？→ 下一轮 … 直到 done | fail | max_steps
```

五个 crate：

| crate | 职责 |
|---|---|
| `canopy-core` | 命令语法、策略闸门、意图路由、提示词、SSE 客户端、引擎。**不含任何平台代码** |
| `canopy-platform` | macOS：`screencapture`+`sips`；输入用 `enigo`（CGEvent）；屏幕指标/前台 App 用 JXA；`say`。其它平台是 stub |
| `canopy-mcp` | stdio MCP server、任务记录、确认队列 |
| `canopy-cli` | `canopy` 可执行文件：配置、终端确认、语音循环、UI 启动 |
| `canopy-ui` | 桌面 UI：本地 HTTP server + 内嵌单页应用 + 任务状态 |

更详细（提示词契约、流式分行、状态机）：[docs/architecture.md](docs/architecture.md)。

### 实测数据

在 Apple M3 / 24 GB / macOS 15.7.9 / 1470×956 pt @2x 屏幕上：

- 从 shell 跑 `canopy observe` 端到端：**265–380 ms** —— 含进程启动、`screencapture`（~180 ms）、`sips`（~50 ms）、JXA 查前台 App 和屏幕尺寸（~120 ms）
- 快路径 `scroll down` / `copy` / `open Safari`（中英文都行）：**0.20 s**，**0 张截图、0 次模型调用**
- 视觉循环（qwen4-max）：单击任务 2.8–4.9 s；两步「打字+提交」5.1–6.3 s；6/6 次通过

不吹更大的数字。一次模型轮次就是「一张截图 + 一次 LLM 流」，离 Skydive 的 17× 差得远。

## 安全

`policy.rs` 是确定性分类器（不是模型），并且**挡在每一个动作前面**：

| 模式 | 行为 |
|---|---|
| `dry_run` | 只规划、只打印，不动手 |
| `review` | 安全动作直接跑；`sensitive` / `dangerous` 的**停下来等你** |
| `auto`（默认） | 全部执行 |

分类器看什么：

- `type` 的文本里含 `delete`、`send`、`pay `、`submit`、`purchase`、`transfer`、`overwrite`… → **sensitive**（或 dangerous）
- `key enter` / `cmd+q` / `cmd+delete` → **sensitive**（回车可能提交表单）
- 其它 → safe

review 模式下 CLI 在终端问你（`[y] 批准 · [n] 拒绝 · [s] 停止`）；走 MCP 时任务停在
`waiting_confirmation`，用 `canopy_confirm` 回答。

**如实说明：** 这道闸门是子串匹配，不是语义判断。重要操作请用 `review` 或 `dry_run`。
`canopy stop` / Ctrl-C 目前是「步与步之间」的检查，还不是全局热键抢占。

## MCP：让别的 agent 驱动 Canopy

`canopy mcp` 是 stdio JSON-RPC 2.0 的 MCP server，任何 MCP 客户端都能加：

Claude Code / Codex 的 skill 在 [`plugin/canopy-computer-use/SKILL.md`](plugin/canopy-computer-use/SKILL.md)
（`plugin/install_plugin.sh claude|codex|all` 会复制过去）。

HTTP 传输（可选 Bearer token）：

```bash
canopy mcp --http 8797 --token $CANOPY_MCP_TOKEN
curl -s -X POST http://127.0.0.1:8797/mcp -H 'Authorization: Bearer '$CANOPY_MCP_TOKEN \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

```bash
claude mcp add canopy -- /path/to/canopy mcp
```

```json
{ "mcpServers": { "canopy": { "command": "/path/to/canopy", "args": ["mcp"] } } }
```

工具：

| 工具 | 用途 |
|---|---|
| `canopy_observe` | 截图 + 尺寸 + 前台 App（图片作为 MCP image block 返回） |
| `canopy_act` | 显式命令过闸门执行 |
| `canopy_run_task` | 丢一个目标给它，后台跑，立刻返回 task id |
| `canopy_task_status` | 日志、总结、待确认请求，可等待 |
| `canopy_confirm` | 批准 / 拒绝挂起的风险动作 |
| `canopy_pending` | 当前有没有待确认请求 |
| `canopy_stop` | 取消正在跑的任务 |
| `canopy_doctor` | 权限 / 环境报告 |
| `canopy_say` | 用 macOS `say` 念出来 |

这就是「大模型当大脑 + Canopy 当反射弧」：你的 agent 负责规划，Canopy 负责看像素、按键盘。
完整示例见 [examples/README.md](examples/README.md)。

## 验证

本 README 里的说法都在 2026-12-16 实测过；完整报告在 [docs/verification.md](docs/verification.md)。

| 检查 | 结果 |
|---|---|
| `cargo test --workspace` —— 40 core + 4 SSE 循环 + 6 MCP + 5 platform + 5 UI 状态 | **60 / 60 通过** |
| `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` | 干净 |
| 真机输入（沙盒页）—— 单击、双击、右键、中文输入、回车、滚动、拖拽 | **8 / 8 通过** |
| `open_url` / `open_app` / `wait` | 通过 |
| 快路径 `canopy run "scroll down"` | **0.20 s**，0 截图，0 模型调用 |
| 安全闸门 —— review 拒绝/批准、风险打字被拦 | 通过 |
| 视觉循环 `qwen4-max`：单击 3/3，打字+提交 3/3 | **6 / 6** |
| 视觉循环 `qwen3-vl-plus`：单击通过 1 次，打字+提交 2 次都点偏同一坐标 | **1 / 3** —— 见下方说明 |
| MCP：initialize / tools/list / act / 后台 task / confirm 流程 / doctor | 通过 |
| UI（`canopy ui` 浮条 + dashboard）：/api/state、/api/run、确认批准/拒绝、/api/stop；来自真实运行的截图 | 通过 |
| 错误路径：没 key、坏 key、空目标、步数耗尽（退出码 1 / 2） | 通过 |
| GitHub Actions ubuntu-latest + macos-latest：构建、clippy、测试 | 全部通过 |
| `canopy talk` 语音循环 | **未实际测试** |

有趣的失败案例：**qwen3-vl-plus** 两次都点了 `527 251`（左侧卡片里，不是输入框），
然后打字、回车（没聚焦）、页面没记录任何事件，它还是报了 “done”。这是模型定位错误，
不是循环的 bug —— 也提醒我们：**弱的视觉模型会自报成功**，所以要看结果、优先用更强的模型。

自己复现（离线 + 沙盒）：

```bash
cargo test --workspace
python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy
```

## 局限

- **平台**：macOS 是实测的参考后端；Linux (X11) 和 Windows 后端在 0.4.0 加入，但目前只过了编译检查，还没在真实桌面上跑过。浮条仅 macOS。
- **没有连续视频和实时音频**。公开模型 API 给不了这条通道；每轮一张截图是诚实的上限。
- **界面是一条小浮条**（AppKit 面板 + WKWebView）加可选 dashboard，还不是完整 macOS App：暂时没有窗口外的点击标注/overlay。
- **语音输入**（0.3.0）：浮条 🎤 或 ⌥⇧Space 录一段 → 可配置的 ASR 模型转写 → 填进目标框；`canopy talk` 是终端循环。需要 `ffmpeg` + 麦克风权限。还不支持流式增量转写 / 本地模型一键下载（可以自己跑 whisper.cpp server 然后把 `voice.base_url` 指过去）。
- **辅助功能元素树是可选开启**（`--ax` / `CANOPY_AX=1`）：macOS AX 遍历对原生/Electron App 最多返回 30 个元素（role、label、中心坐标）；Chrome 网页内容要打开 Chrome 的 accessibility mode（chrome://accessibility）才会出现，而且遍历较慢（每次 ~2.5 秒）。
- 还没有全局热键：取消是在步与步之间检查的。
- **模型选择很重要** —— 见上面 qwen3-vl-plus 的说明。

## Roadmap

- [x] 浮条语音输入 + 可配置 ASR（whisper 兼容 / Qwen3-ASR-Flash）
- [ ] 流式增量转写、本地 STT 模型下载
- [ ] 全局热键停止 / 鼠标一动就暂停
- [x] 带中心坐标的辅助功能元素树（`--ax`）
- [x] 决策模型（“目标完成了吗？”）—— `--decider` / `decider.enabled`
- [x] 按 App 的 notes（`app_notes`）、private apps 护栏（`private_apps`）
- [x] Linux X11 + Windows 后端（0.4.0，实验性）
- [ ] 迷你悬浮 companion / guide 模式
- [ ] 指针打断：鼠标一动就暂停
- [ ] 密码框排除、onboarding / 设置 UI、benchmark
- [ ] 连续的变化门控屏幕流

对应 Freefall 的差距分析见 [docs/comparison.md](docs/comparison.md)。

## 开发

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --workspace          # 60 个测试，不联网、不碰屏幕
python3 scripts/sandbox/e2e.py  # 真机输入 E2E（需要 Chrome）
bash scripts/build_bar.sh        # 编译原生浮条（需要 clang）
```

```
crates/canopy-core/      语法 · 闸门 · 路由 · 提示词 · LLM 客户端 · 引擎
crates/canopy-platform/  macOS 截屏、输入、JXA、doctor
crates/canopy-mcp/       stdio JSON-RPC server
crates/canopy-cli/       canopy 可执行文件
crates/canopy-ui/        桌面 UI：本地 server + 内嵌页面 + 状态
crates/canopy-ui/native/ canopy-bar.m —— AppKit 浮条（560 pt NSPanel + WKWebView）
scripts/sandbox/         本地页面 + server + E2E driver
docs/                    architecture.md · design-notes.md · verification.md · ui.md · assets/
```

集成测试 [crates/canopy-core/tests/streaming_loop.rs](crates/canopy-core/tests/streaming_loop.rs) 会起一个本地 TCP 服务，
像 OpenAI 兼容接口那样说 SSE，然后断言：**命令是在流还没读完时就被执行**的、垃圾行会被跳过、
review 模式下被拒绝的动作不会到达平台层。

## FAQ

**这是 OpenAI 的 Skydive 吗？**
不是。Canopy 是受发布文章启发、独立且无关联的开源项目。Skydive 是闭源的 ChatGPT/macOS 功能。

**必须用 OpenAI 吗？**
不用 —— 任何支持视觉和流式的 OpenAI 兼容 `/chat/completions` 端点都行。本次验证用的是
DashScope 的 `qwen4-max`；OpenRouter、Ollama、LM Studio 是同一套接口。

**为什么没有 Skydive 的 17× 快？**
因为 17× 来自私有的实时视频/音频推理通道，不是提示词。Canopy 选的是可复现的折中：
简单命令走本地快路径 + 每轮模型一张截图。见 [design-notes.md](docs/design-notes.md)。

**能离线吗？**
快路径、`observe`、沙盒测试都是本地的。规划需要一个视觉模型端点 —— 把 `CANOPY_BASE_URL`
指向本地 Ollama/LM Studio 就能全离线。

**模型点错了怎么办？**
会发生（见验证里的 qwen3-vl-plus 那行）。用 `review`/`dry_run`、更强的视觉模型、更小的
`--max-steps`，并看运行记录。`click` 便宜可撤销，所以有后果的动作才要过闸门。

**会偷偷上传吗？**
没有遥测。截图只会发给你配置的模型端点。

## 致谢

站在这一波开源 Skydive 复刻（2026 年 12 月）的肩膀上：
[Freefall](https://github.com/walidboulanouar/freefall)、
[localdive](https://github.com/EschatiaLabs/localdive)、
[Opensky](https://github.com/saadkamal/opensky)、
[OpenSky](https://github.com/icodehq/opensky)；
以及更早的地基：[trycua/cua](https://github.com/trycua/cua)、[UI-TARS-desktop](https://github.com/bytedance/UI-TARS-desktop)、
[Bytebot](https://github.com/bytebot-ai/bytebot)、[screenpipe](https://github.com/screenpipe/screenpipe)。

干重活的 Rust crate：[enigo](https://github.com/enigo-rs/enigo)（CGEvent）、
[ureq](https://github.com/algesten/ureq)、[clap](https://github.com/clap-rs/clap)、
[serde](https://github.com/serde-rs/serde)。

## License

MIT © [WilShi](https://github.com/WilShi)
