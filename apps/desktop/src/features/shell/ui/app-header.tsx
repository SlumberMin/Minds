import type { SessionModel } from "@minds/runtime-contract";
import { Button, IconButton } from "@minds/ui";
import { PanelLeft, Search, Square } from "lucide-react";
import { ApprovalBadge } from "../../../components/approval-badge";
import { ModelPicker } from "../../../components/model-picker";
import type { View } from "../../../components/nav-rail";
import { WindowControls } from "../../../components/window-controls";
import { useCapability } from "../../conversation/model/capability-store";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { useApprovalPolicyStore } from "../../settings/model/approval-policy-store";
import { TaskIndicator } from "./task-indicator";
import { WorkspaceSelector } from "./workspace-selector";

const PAGE: Record<View, string> = {
	conversation: "工作台",
	workspace: "工作区文件",
	traces: "运行记录",
	tools: "工具箱",
	settings: "设置",
};
export function AppHeader({
	setup,
	view,
	cwd,
	sessionTitle,
	sessionId,
	model,
	sidebarCollapsed,
	onToggleSidebar,
	onOpenPalette,
	onOpenWorkspace,
	pendingCount,
	onShowPending,
}: {
	setup: boolean;
	view: View;
	cwd: string | null;
	sessionTitle: string | null;
	sessionId: string | null;
	model: SessionModel | null;
	sidebarCollapsed: boolean;
	onToggleSidebar: () => void;
	onOpenPalette: () => void;
	onOpenWorkspace: (id: string) => void;
	pendingCount: number;
	onShowPending: () => void;
}) {
	const phase = useConversationStore((state) => state.phase);
	const abort = useConversationStore((state) => state.abort);
	const approvalMode = useApprovalPolicyStore((state) => state.policy.mode);
	const modelSwitch = useCapability("modelSwitch");
	const interrupt = useCapability("interrupt");
	const live = phase === "streaming" || phase === "awaiting-input";

	if (setup)
		return (
			<header className="workbench-toolbar" data-tauri-drag-region>
				<span data-tauri-drag-region className="text-sm font-medium">
					设置 Minds
				</span>
				<WindowControls />
			</header>
		);
	return (
		<header
			className="workbench-toolbar"
			data-busy={live || pendingCount > 0 ? "true" : undefined}
			data-tauri-drag-region
		>
			<div className="workbench-heading">
				{view !== "settings" && (
					<IconButton
						variant="ghost"
						size="lg"
						label={sidebarCollapsed ? "展开侧栏" : "收起侧栏"}
						onClick={onToggleSidebar}
					>
						<PanelLeft size={17} strokeWidth={1.65} />
					</IconButton>
				)}
				{sessionId && <TaskIndicator onShowPending={onShowPending} />}
				{(view !== "conversation" || !sessionId) && (
					<span className="workbench-page" data-tauri-drag-region>
						{PAGE[view]}
					</span>
				)}
				{view !== "settings" && <WorkspaceSelector cwd={cwd} onOpenWorkspace={onOpenWorkspace} />}
				{sessionTitle && view === "conversation" && (
					<span className="workbench-title" title={sessionTitle}>
						{sessionTitle}
					</span>
				)}
			</div>
			<div className="workbench-tools">
				{model && view !== "settings" && (
					<ModelPicker
						sessionId={sessionId}
						model={model}
						disabled={!modelSwitch.enabled}
						disabledReason={modelSwitch.reason}
					/>
				)}
				{view === "conversation" && <ApprovalBadge mode={approvalMode} />}
				{live && interrupt.enabled && view !== "conversation" && (
					<Button
						size="lg"
						variant="ghost"
						onClick={() => void abort()}
						icon={<Square size={13} aria-hidden="true" />}
					>
						停止
					</Button>
				)}
				<IconButton
					label="打开命令面板（Ctrl/Cmd+K）"
					variant="ghost"
					size="lg"
					onClick={onOpenPalette}
				>
					<Search size={17} strokeWidth={1.65} />
				</IconButton>
				<WindowControls />
			</div>
		</header>
	);
}
