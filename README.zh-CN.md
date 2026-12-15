# Canopy

**对你的 Mac 说话。** 一个用 Rust 写的开源「实时电脑操作」实现 —— 灵感来自 [OpenAI 的 Skydive](https://openai.com/index/meet-skydive/)，但做成了单文件二进制、一套很小的命令语言，以及任何 agent 都能接入的 MCP server。

[![CI](https://github.com/WilShi/canopy/actions/workflows/ci.yml/badge.svg)](https://github.com/WilShi/canopy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**截图 → 规划 → 执行 → 再截图**，一轮一轮来。简单命令完全不经过模型；有风险的动作要过一道确定性闸门。全程流式：模型还在写第二行，第一个点击就已经落下去了。

<sub>[English](README.md) · 简体中文</sub>

```text
$ canopy run "找到图库里的第 3 张图片并下载"

canopy · model gpt-5.2 · policy review · max steps 12
goal: 找到图库里的第 3 张图片并下载
step 1/12
  observe 1440x936 in 321 ms · app Safari · changed=false
  > scroll down 6
  ok scroll down 6  (9 ms, scrolled down 6)
  > click 512 318
  ok click 512 318  (14 ms, clicked 512,318)
  ...
✓ downloaded the 3rd image
```

---

## 为什么又写一个？

Skydive 的速度来自 OpenAI 的私有栈：把整块桌面的**实时视频流**加麦克风音频直接灌进模型。公开 API 买不到这条通道 —— Skydive 发布 48 小时内冒出来的那批开源复刻（[Freefall](https://github.com/walidboulanouar/freefall)、[localdive](https://github.com/EschatiaLabs/localdive)、[Opensky](https://github.com/saadkamal/opensky)、[OpenSky](https://github.com/icodehq/opensky)）不约而同得出同一个结论，然后不约而同做成了同一套东西：

- 按需观察（每轮一张截图）
- **简单请求根本不观察**（本地意图路由）
- 规划按**一行一条命令**流式输出，写完一行就执行一行
- 每个动作前面放一道**确定性安全闸门**

Canopy 就是这套架构的 Rust 版。它不承诺 Skydive 的速度，它提供的是一份干净、可审计、依赖极少的实现：终端能用，也能接进任意 MCP 客户端。

| | Canopy | Swift/Python 桌面克隆 | Skydive |
|---|---|---|---|
| 形态 | 单二进制：CLI + MCP stdio server | app + runtime | ChatGPT 桌面 App |
| 无屏幕也能跑全引擎测试 | ✅ | 一般没有 | — |
| 平台 | macOS（v0.1） | macOS | macOS |
| 连续视频 / 实时音频 | ❌（公开 API 没有） | ❌ | ✅ |
| 不走模型的快路径 | ✅ 中英双语 | ✅ | n/a |
| 安全闸门 | 确定性分类器 + 确认队列 | 各有不同 | 厂商安全栈 |
| 许可 | MIT | MIT / Apache-2.0 | 闭源 |

这些项目具体怎么做的、我抄了哪几条，见 [docs/design-notes.md](docs/design-notes.md)。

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
export CANOPY_BASE_URL=https://api.openai.com/v1  # 或 OpenRouter / Ollama / LM Studio

# 3. 看一眼（不需要 key）
./target/release/canopy observe --out /tmp/screen.jpg

# 4. 干点活
./target/release/canopy run "打开日历，看看下午三点有没有会"
```

安装到 PATH：`cargo install --path crates/canopy-cli`。

### 子命令

| 命令 | 作用 |
|---|---|
| `canopy run "<目标>"` | 截图 → 规划 → 执行，循环到 `done` |
| `canopy observe --out f.jpg` | 截屏并打印尺寸 / 前台 App / 指纹 |
| `canopy act "click 120 240" "key enter"` | 显式命令逐条过闸门 |
| `canopy talk` | 语音循环：录音 → Whisper 兼容转写 → 执行 |
| `canopy mcp` | 启动 stdio MCP server |
| `canopy doctor` | 权限与环境体检 |
| `canopy config [--init]` | 打印生效配置（key 脱敏）/ 写一份初始配置 |
| `canopy demo` | 离线脚本演示（不联网、不碰屏幕） |

全局参数：`--model`、`--base-url`、`--policy dry_run|review|auto`、`--max-steps N`、`--ax`（附带简要辅助功能摘要）、`--config PATH`。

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
done <一句话总结>
fail <原因>
```

坐标是你**看到的那张截图**里的像素坐标（每轮只附一张图，之前的屏幕用 `SCREEN CHANGED` / `SCREEN UNCHANGED` 概括）。平台层负责把它映射回屏幕点坐标。

## 安全

`policy.rs` 是确定性分类器（不是模型），并且**挡在每一个动作前面**：

| 模式 | 行为 |
|---|---|
| `dry_run` | 只规划、只打印，不动手 |
| `review`（默认） | 安全动作直接跑；`sensitive` / `dangerous` 的**停下来等你** |
| `auto` | 全部执行 |

分类器看什么：

- `type` 的文本里含 `delete`、`send`、`pay `、`submit`、`purchase`、`transfer`、`overwrite`… → **sensitive**（或 dangerous）
- `key enter` / `cmd+q` / `cmd+delete` → **sensitive**（回车可能提交表单）
- 其它 → safe

review 模式下 CLI 在终端问你（`[y] 批准 · [n] 拒绝 · [s] 停止`）；走 MCP 时任务停在 `waiting_confirmation`，用 `canopy_confirm` 回答。

**如实说明：** 这道闸门是子串匹配，不是语义判断。重要操作请用 `review` 或 `dry_run`。`canopy stop` / Ctrl-C 目前是「步与步之间」的检查，还不是全局热键抢占。

## MCP：让别的 agent 驱动 Canopy

`canopy mcp` 是 stdio JSON-RPC 2.0 的 MCP server，任何 MCP 客户端都能加：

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

四个 crate：

| crate | 职责 |
|---|---|
| `canopy-core` | 命令语法、策略闸门、意图路由、提示词、SSE 客户端、引擎。**不含任何平台代码** |
| `canopy-platform` | macOS：`screencapture`+`sips`；输入用 `enigo`（CGEvent）；屏幕指标/前台 App 用 JXA；`say`。其它平台是 stub |
| `canopy-mcp` | stdio MCP server、任务记录、确认队列 |
| `canopy-cli` | `canopy` 可执行文件：配置、终端确认、语音循环 |

更详细：[docs/architecture.md](docs/architecture.md)。

### 实测数据

- 从 shell 跑 `canopy observe` 端到端：**321 ms** —— 包含进程启动、`screencapture`（~180 ms）、`sips` 缩放转 JPEG（~50 ms）、JXA 查前台 App 和屏幕尺寸（~120 ms）。（Apple M3 Max，macOS 15.7，1470×956 pt @2x → 1440×936 JPEG。）
- 快路径 `scroll down` / `copy` / `open Safari`（中英文都行）：**0 张截图、0 次模型调用** —— 这正是 Opensky 测出滚屏 266 ms 的原因。
- 44 个测试，全部离线：31 个 core 单测、4 个基于本地 SSE mock 的流式集成测试、6 个 MCP 测试、3 个按键组合测试。

不吹更大的数字。一次模型轮次就是「一张截图 + 一次 LLM 流」，离 Skydive 的 17× 差得远。

## 局限

- **仅 macOS**。平台层是 macOS；核心引擎、CLI 解析、MCP server 在任何平台都能编。
- **没有连续视频和实时音频**。公开模型 API 给不了这条通道；每轮一张截图是诚实的上限。
- **没有悬浮窗**（没有「我要点这儿」的标注），没有菜单栏 App。
- **语音走云端 Whisper**，不是本地；需要 ffmpeg 和麦克风权限。
- **辅助功能摘要很浅**（窗口标题），默认关闭（`--ax`）。
- **`canopy talk` 是实验性的** —— 录音路径取决于终端有没有麦克风权限。
- 还没有全局热键：取消是在步与步之间检查的。

## Roadmap

- [ ] 全局热键停止 / 鼠标一动就暂停
- [ ] 把可选的辅助功能树片段（候选元素）放进提示词
- [ ] 小决策模型做快速 yes/no（Freefall / localdive 的做法）
- [ ] 本地 Whisper 或 SenseVoice
- [ ] dry-run 的迷你悬浮标注
- [ ] Linux X11 平台（trait 已经留好了）

## 开发

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --workspace          # 44 个测试，不联网、不碰屏幕
```

```
crates/canopy-core/     语法 · 闸门 · 路由 · 提示词 · LLM 客户端 · 引擎
crates/canopy-platform/ macOS 截屏、输入、JXA、doctor
crates/canopy-mcp/      stdio JSON-RPC server
crates/canopy-cli/      canopy 可执行文件
docs/                   architecture.md · design-notes.md
```

集成测试 `crates/canopy-core/tests/streaming_loop.rs` 会起一个本地 TCP 服务，像 OpenAI 兼容接口那样说 SSE，然后断言：**命令是在流还没读完时就被执行**的、垃圾行会被跳过、review 模式下被拒绝的动作不会到达平台层。

## License

MIT © [WilShi](https://github.com/WilShi)
