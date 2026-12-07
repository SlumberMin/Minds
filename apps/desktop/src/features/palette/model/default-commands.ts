/**
 * The commands Minds ships with.
 *
 * Registered by the app at startup. Each entry is a thin closure over existing
 * stores — the registry holds no state of its own, so a command can be added or
 * replaced without touching the palette.
 */
import { useConversationStore } from "../../conversation/model/conversation-store";
import { getDemoRuntimeId, getRuntimePort } from "../../conversation/model/runtime-port";
import { savedApprovalMode } from "../../setup/model/wizard-store";
import { type CommandDefinition, commands, notifyCommandsChanged } from "../model/command-registry";

/** Open a fresh session on the same runtime the current one uses. */
async function startNewSession(): Promise<void> {
	const port = getRuntimePort();
	const runtimes = await port.listRuntimes();
	const runtimeId = runtimes[0]?.id ?? getDemoRuntimeId();
	const sessionId = `session-${Date.now().toString(36)}`;
	await useConversationStore.getState().close();
	await useConversationStore.getState().open({ sessionId, cwd: null, title: null }, runtimeId);
}

export function registerDefaultCommands(handlers: {
	openPalette: () => void;
	reloadSessions: () => void;
	toggleTheme: () => void;
}): void {
	const definitions: CommandDefinition[] = [
		{
			id: "session.new",
			title: "新建会话",
			group: "会话",
			keywords: ["new", "chat", "create"],
			shortcut: "Ctrl N",
			run: startNewSession,
		},
		{
			id: "session.reload",
			title: "刷新会话列表",
			group: "会话",
			keywords: ["refresh", "sessions", "list"],
			run: handlers.reloadSessions,
		},
		{
			id: "session.close",
			title: "关闭当前会话",
			group: "会话",
			keywords: ["close", "end"],
			run: () => useConversationStore.getState().close(),
		},
		{
			id: "conversation.abort",
			title: "中止当前回答",
			group: "会话",
			keywords: ["abort", "stop", "cancel", "interrupt"],
			shortcut: "Esc",
			run: () => useConversationStore.getState().abort(),
			enabled: () => {
				const { phase } = useConversationStore.getState();
				return phase === "streaming" || phase === "awaiting-input";
			},
		},
		{
			id: "settings.approval",
			title: "查看审批模式",
			group: "设置",
			keywords: ["approval", "mode", "permission", "yolo"],
			run: () => {
				// The mode is chosen in the wizard and stored; the command reports it
				// rather than pretending it can change it mid-session, which would
				// require restarting the runtime.
				const mode = savedApprovalMode();
				const label = mode === "yolo" ? "全部放行" : mode === "read-only" ? "只读" : "写操作需审批";
				window.alert(`当前审批模式：${label}\n修改后需要重新打开会话。`);
			},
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
