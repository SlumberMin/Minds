/**
 * Chinese hints for OMP's built-in slash commands, shown after the runtime's
 * own description. Unknown commands keep only the runtime's text.
 */
const LABELS: Record<string, string> = {
	model: "切换模型",
	login: "登录服务商",
	logout: "退出登录",
	new: "新建会话",
	clear: "清空上下文",
	compact: "压缩上下文",
	resume: "恢复会话",
	fork: "分叉会话",
	tree: "会话分支树",
	export: "导出会话",
	settings: "设置",
	help: "帮助",
	btw: "顺便问一句（不打断）",
	cost: "查看用量与费用",
	usage: "查看用量",
	mcp: "MCP 服务",
	skills: "技能",
	agents: "代理",
	plan: "计划模式",
	undo: "撤销",
	review: "审查改动",
	init: "初始化项目说明",
	thinking: "思考强度",
	quit: "退出",
	exit: "退出",
};

export function slashLabel(name: string): string | null {
	return LABELS[name.toLowerCase()] ?? null;
}
