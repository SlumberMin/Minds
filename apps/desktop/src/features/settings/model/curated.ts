/**
 * Which of the runtime's ~688 settings a person should see, and what to call
 * them.
 *
 * `omp config list` is the runtime's whole surface: terminal rendering
 * (`tui.*`, `statusLine.*`, `display.shimmer`), experimental subsystems
 * (`hindsight.*`, `mnemopi.*`), and internal tuning (`gc.*`, `retry.*`). Showing
 * all of it is not a settings page, it is a config dump — the user has to guess
 * which of 688 switches matter.
 *
 * So this module answers two questions: does a key belong in the default view,
 * and what is it called in Chinese.
 */

/** A curated setting: the key, a Chinese label, and why it matters. */
export interface CuratedEntry {
	key: string;
	label: string;
	/** One line on what changes when the user touches it. */
	hint: string;
}

/** The keys worth showing, in display order. */
export const CURATED: readonly CuratedEntry[] = [
	{
		key: "tools.approvalMode",
		label: "引擎默认权限",
		hint: "这是 AI 引擎的全局默认值。请在对话右上角调整 Minds 的访问权限。",
	},
	{
		key: "defaultThinkingLevel",
		label: "默认思考深度",
		hint: "越高，模型会花越多时间思考。实际可用选项取决于模型。",
	},
	{
		key: "compaction.enabled",
		label: "自动整理长对话",
		hint: "把较早的消息整理成摘要，给后续对话留出空间。",
	},
	{
		key: "compaction.thresholdPercent",
		label: "何时整理对话",
		hint: "达到设定的容量占比后开始整理。选“自动”可让引擎决定。",
	},
	{
		key: "retry.enabled",
		label: "失败自动重试",
		hint: "网络暂时不可用或请求过多时，稍后再试。",
	},
	{
		key: "retry.maxRetries",
		label: "最大重试次数",
		hint: "自动重试达到次数上限后停止。",
	},
	{
		key: "model.toolCallLoopGuard.enabled",
		label: "防止重复执行",
		hint: "让引擎在工具反复执行相同操作时介入。",
	},
	{
		key: "model.loopGuard.enabled",
		label: "防止重复回复",
		hint: "当模型不断重复同一段内容时，停止生成。",
	},
	{
		key: "read.defaultLimit",
		label: "每次默认读取",
		hint: "未指定范围时一次读取的行数。长文件可以分段读完。",
	},
	{
		key: "tools.maxTimeout",
		label: "工具超时上限",
		hint: "限制助手能给工具设置的最长执行时间。",
	},
	{
		key: "bash.enabled",
		label: "允许执行命令",
		hint: "关闭后，助手不能通过命令行执行任务。",
	},
	{
		key: "git.enabled",
		label: "允许 Git 工具",
		hint: "关闭后模型不能读取或操作仓库。",
	},
	{
		key: "skills.enabled",
		label: "启用技能",
		hint: "让助手使用已安装的技能完成特定任务。",
	},
	{
		key: "mcp.enableProjectConfig",
		label: "允许项目自带的工具扩展",
		hint: "开启后会读取项目目录里的工具扩展配置，并执行项目自带的扩展程序。",
	},
	{
		key: "telemetry.otlpExportEnabled",
		label: "发送运行指标",
		hint: "将运行数据发往指定的监控服务。不使用这类服务时可保持关闭。",
	},
	{
		key: "update.auto",
		label: "自动检查更新",
		hint: "AI 引擎自己检查新版本。",
	},
];

/** Every curated key, for membership tests. */
const CURATED_KEYS = new Set(CURATED.map((entry) => entry.key));

/** Whether a key belongs in the default view. */
export function isRecommended(key: string): boolean {
	return CURATED_KEYS.has(key);
}

/** The Chinese label for a key, or `null` when it is not curated. */
export function labelFor(key: string): string | null {
	return CURATED.find((entry) => entry.key === key)?.label ?? null;
}

/** The hint for a key, or `null`. */
export function hintFor(key: string): string | null {
	return CURATED.find((entry) => entry.key === key)?.hint ?? null;
}

/**
 * A key as a readable fallback name.
 *
 * When the user asks for everything, the internal keys have no translation —
 * inventing one would be worse than showing the real name, which is what they
 * would search for in the runtime's own docs.
 */
export function fallbackLabel(key: string): string {
	return key;
}

/**
 * How many settings the runtime exposes, versus how many are recommended.
 *
 * Shown as "16 项常用，688 项全部" so the user knows the simple view is a
 * choice rather than the whole truth.
 */
export function coverage(all: number): string {
	return `${CURATED.length} 项常用，${all} 项全部`;
}

/** A setting split into the parts the UI renders. */
export interface DescribedSetting {
	key: string;
	/** Chinese label when curated, the raw key otherwise. */
	label: string;
	/** Chinese hint when curated, the runtime's English description otherwise. */
	hint: string;
	/** True when this key is in the recommended set. */
	recommended: boolean;
}
