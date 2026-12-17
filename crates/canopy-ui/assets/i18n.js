/* Canopy UI i18n — English source strings → 简体中文.
   Loaded by bar.html, index.html and settings.html.
   API: canopySetLang(cfg.ui_language)  // 'auto' | 'en' | 'zh'
        canopyT('Ready')               // for strings built in JS
        canopyTranslateDom(node)        // after re-rendering dynamic HTML
*/
(function () {
  'use strict';
  var ZH = {
    /* common + bar */
    'Ready': '就绪',
    'Working…': '处理中…',
    'Needs your OK': '需要你确认',
    'Done': '完成',
    'Failed': '失败',
    'Stopped': '已停止',
    'Stop': '停止',
    'Run': '运行',
    'Deny': '拒绝',
    'Approve': '批准',
    '⚠ NEEDS YOUR OK': '⚠ 需要你确认',
    'Canopy': 'Canopy',
    '⚠ SETUP': '⚠ 首次设置',
    'Screen Recording': '屏幕录制',
    'Accessibility': '辅助功能',
    'Open Settings': '打开设置',
    'First run: two macOS permissions are needed': '首次使用需要两个 macOS 权限',
    'These permissions are asked once — after that Canopy just works.': '这些权限只需授权一次，之后 Canopy 就能直接工作。',
    'Settings opened — turn on Canopy in the list, then come back; this panel updates by itself.': '已打开系统设置：在列表里打开 Canopy 开关，然后回来——这里会自动刷新。',
    'Settings': '设置',
    'Canopy — Settings': 'Canopy — 设置',
    'Settings — opens in your browser': '设置 — 在独立窗口中打开',
    'Quit Canopy': '退出 Canopy',
    'Show details': '显示详情',
    'Run (Enter)': '运行（Enter）',
    'Voice input (⌥⇧Space)': '语音输入（⌥⇧Space）',
    'Ask Canopy to do something…': '让 Canopy 做点什么…',
    'No activity yet.': '还没有活动。',
    'STEP': '步骤',
    '✓ DONE': '✓ 完成',
    '✗ FAILED': '✗ 失败',
    '■ STOPPED': '■ 已停止',
    'stopped by you': '你已停止',
    'MIC ERR': '麦克风错误',
    'NO KEY': '缺少 KEY',
    'No API key set — run: canopy config --init · or set CANOPY_API_KEY': '未设置 API Key — 运行 canopy config --init，或设置 CANOPY_API_KEY',
    'Listening… ': '正在听… ',
    's — speak now': ' 秒 — 现在说',
    'changed': '已变化',
    'same': '未变化',
    'unchanged': '未变化',
    '🎙 MIC': '🎙 麦克风',
    'voice input failed': '语音输入失败',

    /* settings page */
    'All changes saved': '所有更改已保存',
    'Unsaved changes': '有未保存的更改',
    'Save changes': '保存更改',
    'Model': '模型',
    'Voice': '语音',
    'Behavior': '行为',
    'Privacy': '隐私',
    'Interface language': '界面语言',
    'Auto': '自动',
    'Auto (system)': '自动（跟随系统）',
    'The vision model that looks at your screen and plans actions. Anything OpenAI-compatible works (OpenAI, DashScope, OpenRouter, Ollama, LM Studio, vLLM…).': '看着你的屏幕并规划操作的视觉模型。任何 OpenAI 兼容接口都可以（OpenAI、DashScope、OpenRouter、Ollama、LM Studio、vLLM…）。',
    'Apply a provider preset…': '套用供应商预设…',
    'Base URL': 'Base URL',
    'the /v1 endpoint': '即 /v1 接口地址',
    'Model id': '模型 ID',
    'API key': 'API Key',
    'Thinking': '思考 (thinking)',
    'reasoning budget': '推理预算',
    'auto — provider default': 'auto — 供应商默认',
    'off — fastest': 'off — 最快',
    'low — recommended': 'low — 推荐',
    'Image detail': '图像细节',
    'Max output tokens': '最大输出 tokens',
    'Timeout (s)': '超时（秒）',
    'Temperature': '温度',
    'empty = provider default': '留空 = 供应商默认',
    'speech → text': '语音 → 文字',
    'The 🎤 button in the bar records a clip and transcribes it with this model. Two API shapes:': '浮条上的 🎤 按钮会录一段音，并用这个模型转写。支持两种 API 形态：',
    ' = OpenAI-compatible /audio/transcriptions (whisper-1, Groq, whisper.cpp);': ' = OpenAI 兼容 /audio/transcriptions（whisper-1、Groq、whisper.cpp）；',
    ' = audio-capable chat model via input_audio (Qwen3-ASR-Flash: qwen3-asr-flash).': ' = 支持音频的 chat 模型，走 input_audio（Qwen3-ASR-Flash：qwen3-asr-flash）。',
    'API shape': 'API 形态',
    'chat — input_audio in /chat/completions': 'chat — /chat/completions 里的 input_audio',
    'empty = same as planner': '留空 = 同主模型',
    'Language': '语言',
    'ISO code; empty = auto': 'ISO 代码；留空 = 自动检测',
    'Record seconds': '录音秒数',
    'max clip length': '最长录音时长',
    'Stop after silence (ms)': '静音自动停（ms）',
    '0 = wait the full clip': '0 = 等满整段',
    'Custom recorder command': '自定义录音命令',
    '%s = output path; empty = ffmpeg avfoundation': '%s = 输出路径；留空 = ffmpeg avfoundation',
    'Auto-send after transcribing': '转写后自动发送',
    'Speak the result aloud': '语音念出结果',
    'Read the task summary with the system voice when a task finishes (voice reply)': '任务结束后用系统语音念出 summary（语音回复）',
    'Run the transcript immediately instead of only filling the input': '转写后直接执行，而不是只填进输入框',
    'Safety policy, step budget and how much context each look carries.': '安全策略、步数预算，以及每次观察携带多少上下文。',
    'Policy': '策略',
    'review — ask before risky actions': 'review — 有风险的操作先询问',
    'auto — run everything': 'auto — 全部直接执行',
    'dry_run — plan only, touch nothing': 'dry_run — 只规划，不动手',
    'Max steps': '最大步数',
    'Screenshot width (px)': '截图宽度（px）',
    'History steps': '历史步数',
    'History screenshots': '历史截图数',
    'Context budget (tokens)': '上下文预算（tokens）',
    'old steps are dropped above this': '超过就丢最旧的步骤',
    'recent steps also carry their screenshot': '最近几步同时附上当时的截图',
    'Self-knowledge': '自我认知',
    'auto — only when asked about Canopy': 'auto — 只在问 Canopy 自己时',
    'always': '总是',
    'never': '从不',
    'Accessibility element tree': '辅助功能元素树',
    'Send role · label · centre for up to 30 macOS UI elements. Slower on Chrome (~2.5 s).': '每次发送最多 30 个 macOS UI 元素（角色 · 标签 · 中心坐标）。Chrome 上较慢（~2.5 秒）。',
    'Pause when the pointer moves': '鼠标一动就暂停',
    'Screen watch interval (ms)': '屏幕监听间隔（ms）',
    '0 = off; captures while idle': '0 = 关；空闲时持续抓屏',
    'Watch instruction': '监听指令',
    'on change, start this goal (empty = preview only)': '屏幕变化时自动执行这个目标（留空 = 只刷新预览）',
    'Example: tell me if a new message arrives': '例：有新消息时告诉我',
    'If you move the mouse after one of its actions, the task pauses before the next step': '它做完动作后如果你移动了鼠标，下一步开始前会暂停',
    'Decision model': '决策模型',
    'After a round of actions, a cheap judge looks at the screen and answers DONE / CONTINUE': '每轮动作后，用便宜的裁判模型看屏幕并回答 DONE / CONTINUE',
    'Decider model': '裁判模型',
    'empty = planner model': '留空 = 用主模型',
    'Decider base URL': '裁判 base URL',
    'empty = planner base URL': '留空 = 主模型 base URL',
    'Decider API key': '裁判 API Key',
    'Decider max tokens': '裁判最大 tokens',
    'Disable fast path': '禁用 fast path',
    'Always ask the model, even for simple phrases like “scroll down”': '连「scroll down」这种简单指令也一定走模型',
    'Privacy & app notes': '隐私与 App 备注',
    'Private apps: Canopy stops before sending a screenshot while one of these apps is frontmost. App notes are extra instructions shown only when that app is frontmost.': '私有 App：这些 App 在前台时，Canopy 会在发截图前停下。App 备注是只在该 App 在前台时附加的额外指令。',
    'Private apps': '私有 App',
    'comma separated, substring match': '逗号分隔，子串匹配',
    'App notes': 'App 备注',
    'one per line: App name = note': '每行一条：App 名称 = 备注',
    'Extra risky phrases': '额外风险短语',
    'comma separated — these trigger a confirmation': '逗号分隔——命中会触发确认',
    'Dangerous key combos': '危险快捷键',
    'comma separated, e.g. cmd+q': '逗号分隔，例如 cmd+q',
    'Changes are saved to': '更改会保存到',
    'and take effect on the next task — no restart needed. API keys you set here are stored in the macOS Keychain when available (and removed from config.toml); keys already in config.toml stay there.': '，下一个任务生效——不用重启。这里设置的 API Key 在 macOS 上会存进 Keychain（并从 config.toml 移除）；原本就在 config.toml 的 key 保持原样。',
    'Dashboard': '仪表盘',
    'leave empty to keep the current key': '留空则保留当前 key',
    'set ✓': '已设置 ✓',
    'not set': '未设置',
    'falls back to planner key': '回退到主模型 key',
    'Saved to config.toml — takes effect on the next task': '已保存到 config.toml — 下一个任务生效',
    'Could not load config: ': '无法加载配置：',
    'save failed': '保存失败',
    ' · local': ' · 本地',
    'Chrome = This login is a test account.':'Chrome = 这个登录是测试账号。',
    'Notes = The Inbox note is the scratchpad.': 'Notes = Inbox 那条笔记是草稿纸。',

    /* provider presets (server string literals) */
    'Alibaba DashScope (Qwen)': '阿里云 DashScope（通义千问）',
    'OpenAI': 'OpenAI',
    'OpenRouter': 'OpenRouter',
    'Ollama (local)': 'Ollama（本地）',
    'LM Studio (local)': 'LM Studio（本地）',
    'vLLM (local)': 'vLLM（本地）',
    'Custom OpenAI-compatible endpoint': '自定义 OpenAI 兼容端点',
    'qwen4-max (vision) · qwen3-asr-flash for voice · tested with this project': 'qwen4-max（视觉）· 语音用 qwen3-asr-flash · 本项目实测',
    'any vision-capable chat model': '任意支持视觉的 chat 模型',
    'one key, many models — pick a vision model id': '一个 key 用多个模型——选一个视觉模型 id',
    'needs a vision model pulled in Ollama (e.g. ollama pull qwen3-vl:8b)': '需先在 Ollama 拉一个视觉模型（如 ollama pull qwen3-vl:8b）',
    'start the LM Studio server; use its loaded model id': '启动 LM Studio 服务；用其已加载的模型 id',
    'vllm serve <vision model> --port 8000': 'vllm serve <vision model> --port 8000',
    'anything that speaks /chat/completions with image_url content': '任何支持 image_url 的 /chat/completions 服务',

    /* dashboard */
    'desktop agent · macOS': '桌面智能体 · macOS',
    'MODEL': '模型',
    'POLICY': '策略',
    'NEW MISSION': '新任务',
    'Try': '试试',
    'Review': '审核',
    'Dry run': '演练',
    '⌘↵ run': '⌘↵ 运行',
    'No API key detected — export CANOPY_API_KEY (or set model.api_key in config.toml).': '没检测到 API Key — 请导出 CANOPY_API_KEY（或在 config.toml 设置 model.api_key）。',
    'sensitive': '敏感',
    'ACTIVITY': '活动',
    'LIVE SCREEN': '实时屏幕',
    'No screenshot yet': '还没有截图',
    'press ⟳ to look': '点 ⟳ 看一眼',
    'ACTIONS': '操作',
    'ELAPSED': '耗时',
    'No task yet': '还没有任务',
    'RECENT': '最近',
    'Connection lost — is canopy ui still running?': '连接断开 — canopy ui 还在运行吗？',
    'Tell Canopy what to do on your Mac…': '告诉 Canopy 想在你 Mac 上做什么…',
    'Ask before risky actions': '有风险的操作先询问',
    'Plan only — touch nothing': '只规划，不动手',
    'Run everything without asking': '全部直接执行，不询问',
    'Take a screenshot': '截一张图',
    'Ready when you are': '随时可以开始',
    'Type a goal above. Canopy looks at your screen, plans one line at a time, and asks before anything risky.': '在上面输入目标。Canopy 会看你的屏幕，一行行规划操作，有风险先问你。',
    'No tasks yet.': '还没有任务。',
    'No activity yet — type a goal above': '还没有活动 — 在上面输入一个目标',
    'waiting for you': '等你确认',
    'screen changed': '屏幕已变化',
    'looked at ': '查看了 ',
    'fast path': 'fast path',
    'invalid line · ': '无效行 · ',
    'stopped at step ': '停在第 ',
    'step ': '步骤 ',
    ' tasks': ' 个任务',
    ' task': ' 个任务',
    'GOAL': '目标',
    'of': '共',
    'Look': '看',
    'Plan': '规划',
    'Act': '执行',
    'done in ': '完成于 ',
    ' step': ' 步',
    ' steps': ' 步',
    'now': '现在',
    'error': '错误',
    'Screen unavailable': '屏幕不可用',
    'safe': '安全',
    'idle': '就绪',
    'failed': '失败',
    'done': '完成',
    'cancelled': '已停止',
    'waiting_confirmation': '需你确认',
    'dangerous': '危险',
    'review': '审核',
    'auto': '自动',
    'dry_run': '演练',
    'Ollama (local) · local': 'Ollama（本地）',
    'LM Studio (local) · local': 'LM Studio（本地）',
    'vLLM (local) · local': 'vLLM（本地）'
  };

  var TEXT = new WeakMap();
  var ATTR = new WeakMap();
  var ATTRS = ['placeholder', 'title', 'aria-label'];
  var titleOrig = null;

  function norm(s) { return String(s).replace(/\s+/g, ' ').trim(); }
  var ZH_N = {};
  for (var zk in ZH) { if (Object.prototype.hasOwnProperty.call(ZH, zk)) ZH_N[norm(zk)] = ZH[zk]; }

  window.canopyLang = 'en';

  window.canopyResolveLang = function (setting) {
    var v = String(setting || 'auto').toLowerCase();
    if (v === 'zh' || v === 'zh-cn' || v === 'cn' || v === 'chinese') return 'zh';
    if (v === 'en' || v === 'en-us' || v === 'english') return 'en';
    var nav = (navigator.language || navigator.userLanguage || 'en').toLowerCase();
    return nav.indexOf('zh') === 0 ? 'zh' : 'en';
  };

  window.canopyT = function (s) {
    if (window.canopyLang === 'zh') {
      var zh = ZH_N[norm(s)];
      if (zh) return zh;
    }
    return s;
  };

  function applyText(node) {
    var full = TEXT.has(node) ? TEXT.get(node) : node.nodeValue;
    if (!TEXT.has(node)) TEXT.set(node, full);
    var key = norm(full || '');
    if (!key) return;
    if (window.canopyLang === 'zh' && ZH_N[key]) {
      var m = full.match(/^(\s*)([\s\S]*?)(\s*)$/);
      node.nodeValue = m[1] + ZH_N[key] + m[3];
    } else if (node.nodeValue !== full) {
      node.nodeValue = full;
    }
  }

  function applyAttr(el) {
    var rec = ATTR.get(el);
    if (!rec) { rec = {}; ATTR.set(el, rec); }
    for (var i = 0; i < ATTRS.length; i++) {
      var a = ATTRS[i];
      var cur = el.getAttribute(a);
      if (cur === null) continue;
      if (!(a in rec)) rec[a] = cur;
      var en = rec[a];
      var zh = window.canopyLang === 'zh' ? ZH_N[norm(en)] : null;
      var next = zh || en;
      if (cur !== next) el.setAttribute(a, next);
    }
  }

  window.canopyTranslateDom = function (root) {
    if (!root) return;
    var w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
    var n;
    while ((n = w.nextNode())) {
      var p = n.parentNode && n.parentNode.nodeName ? n.parentNode.nodeName : '';
      if (p === 'SCRIPT' || p === 'STYLE') continue;
      applyText(n);
    }
    if (root.querySelectorAll) {
      var els = root.querySelectorAll('[placeholder],[title],[aria-label]');
      for (var i = 0; i < els.length; i++) applyAttr(els[i]);
    }
  };

  window.canopySetLang = function (setting) {
    window.canopyLang = window.canopyResolveLang(setting);
    document.documentElement.lang = window.canopyLang === 'zh' ? 'zh-CN' : 'en';
    if (titleOrig === null) titleOrig = document.title;
    document.title = window.canopyLang === 'zh' ? (ZH_N[norm(titleOrig)] || titleOrig) : titleOrig;
    window.canopyTranslateDom(document.body);
    return window.canopyLang;
  };
})();
