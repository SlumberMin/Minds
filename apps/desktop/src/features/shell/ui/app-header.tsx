/**
 * The window header.
 *
 * One row, fixed at 44 px, and it is also the window's drag handle. Everything
 * in it answers a question the user has while working: which workspace am I
 * in, which conversation is open, which model is answering, what am I allowed
 * to do, and is the engine alive.
 *
 * The row is deliberately quiet. There is no notification badge storm here:
 * the only thing allowed to shout is a blocked agent, and that lives in the
 * context panel, not in the chrome. Theme mode is not here either — it belongs
 * with the other appearance settings, not on every screen.
 */
import { IconButton } from "@minds/ui";
import { Command, PanelLeft } from "lucide-react";
import { ApprovalBadge } from "../../../components/approval-badge";
import { ModelPicker } from "../../../components/model-picker";
import type { CurrentModel } from "../../../components/model-picker-model";
import { RuntimeStatusDot } from "../../../components/runtime-status-dot";
import { useCapability } from "../../conversation/model/capability-store";
import { savedApprovalMode } from "../../setup/model/wizard-store";
import { WorkspaceSelector } from "./workspace-selector";

export interface AppHeaderProps {
	/** Working directory of the open session, when it has one. */
	cwd: string | null;
	sessionTitle: string | null;
	sessionId: string | null;
	model: CurrentModel | null;
	sidebarCollapsed: boolean;
	onToggleSidebar: () => void;
	onOpenPalette: () => void;
	/** Shows a workspace and switches to the workspace view. */
	onOpenWorkspace: (id: string) => void;
	/** How many agent requests are waiting for the user. */
	pendingCount: number;
	/** Opens the context panel on the pending queue. */
	onShowPending: () => void;
}

export function AppHeader({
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
}: AppHeaderProps) {
	const modelSwitch = useCapability("modelSwitch");

	return (
		<header className="flex h-11 shrink-0 items-center gap-2 border-b border-border px-2">
			<IconButton
				label={sidebarCollapsed ? "展开会话侧栏" : "收起会话侧栏"}
				size="md"
				onClick={onToggleSidebar}
			>
				<PanelLeft size={16} strokeWidth={1.5} />
			</IconButton>

			<WorkspaceSelector cwd={cwd} onOpenWorkspace={onOpenWorkspace} />

			{sessionTitle && (
				<>
					<span aria-hidden="true" className="text-muted-foreground">
						/
					</span>
					<span className="truncate text-sm text-muted-foreground">{sessionTitle}</span>
				</>
			)}

			<div className="ml-auto flex items-center gap-2">
				{model !== null && (
					<ModelPicker
						sessionId={sessionId}
						model={model}
						disabled={!modelSwitch.enabled}
						disabledReason={modelSwitch.reason}
					/>
				)}
				<ApprovalBadge mode={savedApprovalMode()} />
				<RuntimeStatusDot />
				<IconButton label="打开命令面板（Ctrl K）" onClick={onOpenPalette}>
					<Command size={16} strokeWidth={1.5} />
				</IconButton>
				{pendingCount > 0 && (
					<button
						type="button"
						className="minds-pressable rounded-full border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground"
						title={`${pendingCount} 个请求等待处理`}
						onClick={onShowPending}
					>
						待处理 {pendingCount}
					</button>
				)}
			</div>
		</header>
	);
}
