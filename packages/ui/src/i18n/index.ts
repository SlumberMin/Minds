/**
 * Where user-facing strings live.
 *
 * There is one language today, so this is not a translation framework — it is
 * the seam where one would go. The rules it keeps:
 *
 * - a string shown to the user lives here, keyed by what it *means*, not where
 *   it appears;
 * - strings are looked up through `t()`, so adding a second language is a data
 *   change rather than a search across forty-two files;
 * - anything that interpolates takes arguments, never concatenation, because
 *   word order differs between languages and `"已保存 " + count` cannot be
 *   translated.
 *
 * Strings stay in Chinese: the app's UI language is a product decision, and
 * machine-translating the current text would make it worse, not bilingual.
 */

/** Every key the UI can ask for. */
export type MessageKey = keyof typeof MESSAGES;

const MESSAGES = {
	// Conversation
	"conversation.connecting": "正在连接 Runtime…",
	"conversation.connecting.hint": "Oh My Pi 启动通常需要一秒左右。连接后会自动显示这个会话的历史。",
	"conversation.empty": "这个会话还没有消息。",
	"conversation.empty.hint":
		"发出第一条消息开始对话。合成 Runtime 会流式回答、运行一次工具并请求一次审批。",
	"conversation.failed": "会话无法继续。",
	"conversation.failed.retry": "重新打开",
	"conversation.input.label": "输入消息",
	"conversation.input.placeholder": "输入消息，Enter 发送，Shift+Enter 换行",
	"conversation.input.connecting": "正在连接 Runtime…",
	"conversation.input.busy": "正在运行，可先中止",
	"conversation.send": "发送",
	"conversation.abort": "中止",
	"conversation.usage.empty": "还没有完成的回合。Runtime 报告用量后会显示在这里。",

	// Sessions
	"sessions.list": "会话",
	"sessions.branches": "分支",
	"sessions.loading": "正在读取会话…",
	"sessions.none": "还没有会话。",
	"sessions.branch.legend": "● 当前末尾 · │ 在当前路径上 · ◇ 另一条分支",
	"sessions.branch.rewind": "回到这里",
	"sessions.branch.fork": "从这里分叉",
	"sessions.branch.forked": "已另存为新会话，可在上面的「会话」列表里找到。",

	// Workspace
	"workspace.none": "还没有打开工作区。",
	"workspace.none.hint": "选择一个目录开始。文件操作全部限制在该目录内，Minds 不会读取其外的路径。",
	"workspace.open": "打开文件夹…",
	"workspace.open.another": "打开另一个文件夹",
	"workspace.files": "文件",
	"workspace.terminal": "终端",
	"workspace.diff": "差异",
	"workspace.pickFile": "从左侧选择文件查看。",
	"workspace.file.readonly": "只读",
	"workspace.file.save": "保存",
	"workspace.file.history": "历史",
	"workspace.notRepository": "这个文件夹不是 Git 仓库。",
	"workspace.notRepository.hint": "文件浏览和终端仍然可用。",
	"workspace.clean": "工作区干净。",

	// Settings
	"settings.title": "设置",
	"settings.search": "搜索设置项…",
	"settings.showAll": "显示全部",
	"settings.showCurated": "只看常用",
	"settings.noMatch": "没有匹配的设置项。",
	"settings.permissions": "工具权限",

	// Diagnostics
	"diagnostics.title": "诊断",
	"diagnostics.privacy":
		"Minds 不发送任何遥测。运行时的启动、重启与失败会写进本地日志，反馈问题时附上即可。",
} as const;

/**
 * Look up a message.
 *
 * `vars` fills `{name}` placeholders. A missing key returns the key itself
 * rather than throwing: a settings row with a visible `settings.title` is
 * obviously broken and cannot crash a screen mid-render.
 */
export function t(key: MessageKey, vars?: Record<string, string | number>): string {
	const template: string = MESSAGES[key] ?? key;
	if (!vars) return template;
	return template.replace(/\{(\w+)\}/g, (match, name: string) => {
		const value = vars[name];
		return value === undefined ? match : String(value);
	});
}

/** Every message, for a completeness test. */
export function allMessages(): Readonly<Record<string, string>> {
	return MESSAGES;
}
