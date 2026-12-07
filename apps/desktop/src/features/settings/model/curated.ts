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
		label: "工具审批",
		hint: "决定工具在修改文件或执行命令前是否需要你确认。Minds 每次启动时按向导里的选择传入。",
	},
	{
		key: "defaultThinkingLevel",
		label: "默认思考深度",
		hint: "模型在回答前思考多少。越高越慢，通常也更准。",
	},
	{
		key: "compaction.enabled",
		label: "自动压缩上下文",
		hint: "对话变长时自动摘要早期内容，避免超出上下文窗口。",
	},
	{
		key: "compaction.thresholdPercent",
		label: "压缩触发阈值（%）",
		hint: "上下文用到这个比例时开始压缩。",
	},
	{
		key: "retry.enabled",
		label: "失败自动重试",
		hint: "请求失败（限流、网络）时自动重试。",
	},
	{
		key: "retry.maxRetries",
		label: "最大重试次数",
		hint: "一次请求最多重试几次。",
	},
	{
		key: "model.toolCallLoopGuard.enabled",
		label: "工具调用循环保护",
		hint: "检测重复的工具调用模式并打断，避免空转烧钱。",
	},
	{
		key: "model.loopGuard.enabled",
		label: "输出循环保护",
		hint: "检测模型重复输出并停止。",
	},
	{
		key: "read.defaultLimit",
		label: "读取文件行数上限",
		hint: "模型读文件时默认最多读多少行。",
	},
	{
		key: "tools.maxTimeout",
		label: "工具超时（秒）",
		hint: "单个工具执行的最长时间。",
	},
	{
		key: "bash.enabled",
		label: "允许执行命令",
		hint: "关闭后模型不能用 bash 工具。",
	},
	{
		key: "git.enabled",
		label: "允许 Git 工具",
		hint: "关闭后模型不能读取或操作仓库。",
	},
	{
		key: "skills.enabled",
		label: "启用 Skills",
		hint: "允许加载技能包。",
	},
	{
		key: "mcp.enableProjectConfig",
		label: "允许项目内 MCP 配置",
		hint: "开启后会读取项目目录里的 MCP 配置，这会执行项目自带的服务器。",
	},
	{
		key: "telemetry.otlpExportEnabled",
		label: "导出遥测",
		hint: "把运行指标发到 OTLP 端点。Minds 默认不开启，也不建议开启。",
	},
	{
		key: "update.auto",
		label: "自动检查更新",
		hint: "OMP 自己检查新版本。",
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
 * Shown as "16 项常用 · 688 项全部" so the user knows the simple view is a
 * choice rather than the whole truth.
 */
export function coverage(all: number): string {
	return `${CURATED.length} 项常用 · ${all} 项全部`;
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
