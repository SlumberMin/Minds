import { ChevronRight } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { AgentDock } from "../../expression/ui/agent-dock";
import { taskStatus } from "../model/task-status";
import "./task-indicator.css";

export function TaskIndicator({ onShowPending }: { onShowPending: () => void }) {
	const { kind, title, detail } = useConversationStore(useShallow(taskStatus));
	const pending = useConversationStore((state) => state.pendingRequests.length > 0);
	const action = kind === "waiting" && pending;
	const label = detail ? `${title} · ${detail}` : title;
	const summary = (
		<span className="task-indicator-copy">
			<strong>{title}</strong>
			{detail && <small>{detail}</small>}
		</span>
	);
	return (
		<div
			className="task-indicator"
			data-state={kind}
			role="status"
			aria-atomic="true"
			title={label}
		>
			<span className="task-avatar" aria-hidden="true">
				<AgentDock size={50} />
			</span>
			{action ? (
				<button type="button" onClick={onShowPending} aria-label={label}>
					{summary}
					<ChevronRight size={14} aria-hidden="true" />
				</button>
			) : (
				summary
			)}
		</div>
	);
}
