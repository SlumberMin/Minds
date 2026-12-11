/**
 * Commands that exist because some state does: sessions, models, folders, and
 * the settings groups.
 *
 * They are sources rather than registrations because the list changes while the
 * app runs — a new session appears, a folder is opened — and re-registering on
 * every change would leave stale ids behind. A source is asked for its commands
 * when the palette looks, so what it returns is what is true right now.
 *
 * Every entry routes through the same registry as the static commands: the
 * palette never learns a second way to do something.
 */
import { isTauriHost, type ModelEntry, type SessionSummaryDto } from "../../../bridge";
import { isCurrent } from "../../../components/model-picker-model";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { useModelsStore } from "../../conversation/model/models-store";
import { cwdLabel, useSessionListStore } from "../../sessions/model/session-list-store";
import { SETTINGS_GROUPS, type SettingsGroupId } from "../../settings/model/settings-nav";
import { useToolsStore } from "../../tools/model/tools-store";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";
import type { CommandDefinition, CommandSource } from "./command-registry";
import { commands } from "./command-registry";

export interface DynamicHandlers {
	openSession: (session: SessionSummaryDto) => void;
	switchModel: (model: ModelEntry) => void;
	openWorkspace: (id: string) => void;
	openSettings: (group: SettingsGroupId) => void;
}

function sessionCommands(handlers: DynamicHandlers): CommandDefinition[] {
	const { sessions } = useSessionListStore.getState();
	return sessions.map((session) => ({
		id: `session.open.${session.id}`,
		title: session.title.trim() || cwdLabel(session.cwd) || session.id,
		group: "会话" as const,
		keywords: [session.cwd, session.id],
		searchOnly: true,
		run: () => handlers.openSession(session),
		disabledReason: () =>
			useConversationStore.getState().sessionId === session.id ? "已经是当前对话" : null,
	}));
}

function modelCommands(handlers: DynamicHandlers): CommandDefinition[] {
	return useModelsStore.getState().models.map((model) => ({
		id: `model.use.${model.selector}`,
		title: `使用模型 ${model.name || model.id}`,
		group: "模型" as const,
		keywords: [model.provider, model.id, model.selector],
		searchOnly: true,
		run: () => handlers.switchModel(model),
		disabledReason: () => {
			if (!isTauriHost) return "浏览器预览不切换本机模型";
			const state = useConversationStore.getState();
			if (!state.sessionId) return "先打开一个对话";
			return isCurrent(state.model, model) ? "当前正在使用" : null;
		},
	}));
}

function workspaceCommands(handlers: DynamicHandlers): CommandDefinition[] {
	const { workspaces } = useWorkspaceStore.getState();
	return [
		{
			id: "workspace.add",
			title: "打开文件夹…",
			group: "工作区",
			keywords: ["folder", "directory", "open", "add"],
			run: () => void useWorkspaceStore.getState().addPicked(),
			disabledReason: () => (isTauriHost ? null : "浏览器预览没有文件对话框"),
		},
		...workspaces.map((workspace) => ({
			id: `workspace.open.${workspace.id}`,
			title: `打开工作区 ${workspace.name}`,
			group: "工作区" as const,
			keywords: [workspace.name, "workspace", "folder"],
			run: () => handlers.openWorkspace(workspace.id),
		})),
	];
}

function settingsCommands(handlers: DynamicHandlers): CommandDefinition[] {
	return SETTINGS_GROUPS.map((group) => ({
		id: `settings.group.${group.id}`,
		title: `设置 · ${group.label}`,
		group: "设置" as const,
		keywords: [group.label, group.summary, "settings"],
		run: () => handlers.openSettings(group.id),
	}));
}

function toolCommands(): CommandDefinition[] {
	const { tools } = useToolsStore.getState();
	return tools.slice(0, 50).map((tool) => ({
		id: `tool.run.${tool.id}`,
		title: `运行工具 ${tool.name}`,
		group: "工具" as const,
		keywords: [tool.id, tool.description, tool.category],
		searchOnly: true,
		run: () => {
			useToolsStore.getState().selectTool(tool.id);
		},
	}));
}

/** Add the live sources; the returned function takes them out again. */
export function registerDynamicCommands(handlers: DynamicHandlers): () => void {
	const sources: CommandSource[] = [
		() => sessionCommands(handlers),
		() => modelCommands(handlers),
		() => workspaceCommands(handlers),
		() => settingsCommands(handlers),
		() => toolCommands(),
	];
	const removers = sources.map((source) => commands.addSource(source));
	return () => {
		for (const remove of removers) remove();
	};
}
