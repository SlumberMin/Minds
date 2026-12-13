import type { SessionModel } from "@minds/runtime-contract";
import { Button, IconButton } from "@minds/ui";
import { PanelLeft, Search, Square } from "lucide-react";
import { ApprovalBadge } from "../../../components/approval-badge";
import { ModelPicker } from "../../../components/model-picker";
import type { View } from "../../../components/nav-rail";
import { WindowControls } from "../../../components/window-controls";
import { useCapability } from "../../conversation/model/capability-store";
import type { ConversationPhase } from "../../conversation/model/conversation-state";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { useApprovalPolicyStore } from "../../settings/model/approval-policy-store";
import { WorkspaceSelector } from "./workspace-selector";

const PAGE: Record<View, string> = {
	conversation: "工作台",
	workspace: "工作区文件",
	traces: "追踪",
	tools: "工具",
	settings: "设置",
};
const STATUS: Record<ConversationPhase, string> = {
	idle: "等待开始",
	opening: "连接中",
	ready: "会话就绪",
	streaming: "运行中",
	"awaiting-input": "等待处理",
	settled: "会话就绪",
	failed: "连接异常",
};

export function AppHeader({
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
				<span className="workbench-page" data-tauri-drag-region>
					{PAGE[view]}
				</span>
				{view !== "settings" && <WorkspaceSelector cwd={cwd} onOpenWorkspace={onOpenWorkspace} />}
				{sessionTitle && view === "conversation" && (
					<span className="workbench-title" title={sessionTitle}>
						{sessionTitle}
					</span>
				)}
			</div>
			<div className="workbench-tools">
				{sessionId && (
					<span
						className="workbench-status"
						title={STATUS[phase]}
						role="status"
						data-live={live ? "true" : undefined}
					>
						<span>{STATUS[phase]}</span>
					</span>
				)}
				{model && view !== "settings" && (
					<ModelPicker
						sessionId={sessionId}
						model={model}
						disabled={!modelSwitch.enabled}
						disabledReason={modelSwitch.reason}
					/>
				)}
				{view === "conversation" && <ApprovalBadge mode={approvalMode} />}
				{pendingCount > 0 && (
					<Button size="lg" title={`${pendingCount} 个请求等待处理`} onClick={onShowPending}>
						待处理 {pendingCount}
					</Button>
				)}
				{live && interrupt.enabled && (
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
