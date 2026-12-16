/**
 * The commands Minds ships with.
 *
 * Registered by the app at startup. Each entry is a thin closure over existing
 * stores — the registry holds no state of its own, so a command can be added or
 * replaced without touching the palette.
 */
import { useConversationStore } from "../../conversation/model/conversation-store";
import type { SettingsGroupId } from "../../settings/model/settings-nav";
import { type CommandDefinition, commands, notifyCommandsChanged } from "../model/command-registry";

export function registerDefaultCommands(handlers: {
	startNewTask: () => void;
	openPalette: () => void;
	reloadSessions: () => void;
	toggleTheme: () => void;
	toggleSidebar: () => void;
	toggleContextPanel: () => void;
	openSettings: (group: SettingsGroupId) => void;
	openGlass: () => void;
	/** Whether the glass overlay can be opened at all on this run. */
	glassUnavailable: () => string | null;
}): void {
	const definitions: CommandDefinition[] = [
		{
			id: "session.new",
			title: "新建任务",
			group: "会话",
			keywords: ["new", "chat", "create"],
			shortcut: "Ctrl N",
			run: handlers.startNewTask,
		},
		{
			id: "session.reload",
			title: "刷新对话列表",
			group: "会话",
			keywords: ["refresh", "sessions", "list"],
			run: handlers.reloadSessions,
		},
		{
			id: "session.close",
			title: "关闭当前对话",
			group: "会话",
			keywords: ["close", "end"],
			run: async () => {
				const { sessionId, stopSession } = useConversationStore.getState();
				if (sessionId) await stopSession(sessionId);
			},
			disabledReason: () =>
				useConversationStore.getState().sessionId ? null : "当前没有打开的对话",
		},
		{
			id: "conversation.abort",
			title: "中止当前回答",
			group: "会话",
			keywords: ["abort", "stop", "cancel", "interrupt"],
			shortcut: "Esc",
			run: () => useConversationStore.getState().abort(),
			disabledReason: () => {
				const { phase } = useConversationStore.getState();
				return phase === "streaming" || phase === "awaiting-input"
					? null
					: "当前没有正在运行的回答";
			},
		},
		{
			id: "settings.approval",
			title: "查看 AI 的操作权限",
			group: "设置",
			keywords: ["approval", "mode", "permission", "yolo"],
			// Jumps to the permissions group, where the mode is explained in full.
			// `alert` would block the webview and say less: that panel states which
			// `--approval-mode` the choice becomes and what OMP's own config holds.
			run: () => handlers.openSettings("permissions"),
		},
		{
			id: "app.palette",
			title: "打开命令面板",
			group: "帮助",
			keywords: ["command", "palette", "search"],
			shortcut: "Ctrl K",
			run: handlers.openPalette,
		},
		{
			id: "app.glass",
			title: "打开玻璃浮窗",
			group: "帮助",
			keywords: ["glass", "overlay", "launcher", "float"],
			shortcut: "Ctrl Alt K",
			run: handlers.openGlass,
			disabledReason: handlers.glassUnavailable,
		},
		{
			id: "view.sidebar",
			title: "收起或展开会话侧栏",
			group: "工作区",
			keywords: ["sidebar", "collapse", "expand", "panel"],
			shortcut: "Ctrl B",
			run: handlers.toggleSidebar,
		},
		{
			id: "view.context-panel",
			title: "打开或收起任务详情",
			group: "工作区",
			keywords: [
				"panel",
				"execution",
				"usage",
				"pending",
				"context",
				"执行步骤",
				"上下文面板",
				"用量",
				"待处理",
			],
			run: handlers.toggleContextPanel,
		},
		{
			id: "app.theme",
			title: "切换主题",
			group: "设置",
			keywords: ["theme", "dark", "light", "system"],
			run: handlers.toggleTheme,
		},
	];

	commands.registerAll(definitions);
	notifyCommandsChanged();
}
