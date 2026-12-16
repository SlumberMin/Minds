/**
 * The right-hand context panel (design doc §6).
 *
 * It has one job: hold what the user has to look at, without taking the
 * transcript away from them. Three views share it —
 *
 * - pending  — what the agent is blocked on. Opens by itself, because a
 *              blocked agent is the one thing that must not be missed.
 * - execution— the tool calls and subagents of the current turn.
 * - usage    — tokens, cost and how full the context window is.
 *
 * The panel never invents data. If the runtime did not report a tool's
 * arguments, the row shows the tool name and nothing else.
 */

import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { IconButton } from "@minds/ui";
import { Activity, Gauge, Inbox, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useCapability } from "../../conversation/model/capability-store";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { needsModal } from "../../conversation/model/request-modal-policy";
import { useSessionStats } from "../../conversation/model/session-stats-store";
import { InteractionCard } from "../../conversation/ui/interaction-card";
import { SubagentPanel } from "../../conversation/ui/subagent-panel";
import { ToolCallList } from "../../conversation/ui/tool-call-list";
import { UsagePanel } from "../../conversation/ui/usage-panel";
import { useShellStore } from "../model/shell-store";
import { panelVisible } from "../model/use-workbench-layout";
import { TurnInspector } from "./turn-inspector";

type PanelView = "pending" | "execution" | "usage";

export function ContextPanel() {
	const panelMode = useShellStore((state) => state.panelMode);
	const setPanelMode = useShellStore((state) => state.setPanelMode);
	const pending = useConversationStore((state) => state.pendingRequests);
	const sessionId = useConversationStore((state) => state.sessionId);
	const requests = useCapability("uiRequests");

	// A request the user has not seen yet reopens a panel they closed: a blocked
	// agent is the one thing that must not be missed. The header's pending badge
	// is what stays visible if they close it again.
	const seen = useRef(new Set(pending.map((request) => request.requestId)));
	useEffect(() => {
		if (panelMode !== "auto" && pending.some((request) => !seen.current.has(request.requestId)))
			setPanelMode("auto");
		seen.current = new Set(pending.map((request) => request.requestId));
	}, [panelMode, pending, setPanelMode]);

	if (!panelVisible(panelMode, requests.enabled && pending.length > 0)) return null;
	const view: PanelView =
		panelMode === "execution" || panelMode === "usage" ? panelMode : "pending";

	return (
		<section
			aria-label="任务详情"
			className="flex h-full w-[336px] shrink-0 flex-col border-l border-border bg-background"
		>
			<div className="flex h-11 shrink-0 items-center gap-1 border-b border-border px-2">
				<PanelTab
					active={view === "pending"}
					icon={<Inbox size={13} strokeWidth={1.5} aria-hidden="true" />}
					label="待处理"
					badge={pending.length > 0 ? pending.length : null}
					onClick={() => setPanelMode("auto")}
				/>
				<PanelTab
					active={view === "execution"}
					icon={<Activity size={13} strokeWidth={1.5} aria-hidden="true" />}
					label="执行步骤"
					onClick={() => setPanelMode("execution")}
				/>
				<PanelTab
					active={view === "usage"}
					icon={<Gauge size={13} strokeWidth={1.5} aria-hidden="true" />}
					label="用量"
					onClick={() => setPanelMode("usage")}
				/>
				<IconButton
					className="ml-auto"
					label="收起任务详情"
					size="sm"
					onClick={() => setPanelMode("hidden")}
				>
					<X size={14} strokeWidth={1.5} />
				</IconButton>
			</div>

			<div className="min-h-0 flex-1 overflow-y-auto p-2.5">
				{view === "pending" && <PendingQueue key={sessionId} requests={pending} />}
				{view === "execution" && <ExecutionView />}
				{view === "usage" && <UsageView />}
			</div>
		</section>
	);
}

function PanelTab({
	active,
	icon,
	label,
	badge,
	onClick,
}: {
	active: boolean;
	icon: React.ReactNode;
	label: string;
	badge?: number | null;
	onClick: () => void;
}) {
	return (
		<button
			type="button"
			aria-pressed={active}
			className={
				active
					? "minds-pressable inline-flex items-center gap-1 rounded-md bg-accent px-2 py-1.5 text-xs font-medium text-foreground"
					: "minds-pressable inline-flex items-center gap-1 rounded-md px-2 py-1.5 text-xs text-muted-foreground hover:bg-accent hover:text-foreground"
			}
			onClick={onClick}
		>
			{icon}
			{label}
			{badge !== null && badge !== undefined && (
				<span className="rounded-full border border-border px-1 text-2xs">{badge}</span>
			)}
		</button>
	);
}

/**
 * The pending queue.
 *
 * One request is open at a time. A stack of open cards would make it unclear
 * which one the agent is actually waiting for, and every card competing for the
 * same attention is a card the user reads badly. Requests that need focus and
 * privacy are never opened here: they get a summary row that opens the modal.
 */
function PendingQueue({ requests }: { requests: readonly UiRequest[] }) {
	const answer = useConversationStore((state) => state.answer);
	const setModalRequestId = useShellStore((state) => state.setModalRequestId);
	const [openId, setOpenId] = useState<string | null>(null);

	// When the queue changes, the open card follows the first waiting request
	// unless the user is working on a specific one.
	const firstId = requests[0]?.requestId ?? null;
	const activeId = openId && requests.some((r) => r.requestId === openId) ? openId : firstId;

	// biome-ignore lint/correctness/useExhaustiveDependencies: firstId is the trigger, not a value the body reads — a new head must collapse a card the user opened earlier.
	useEffect(() => {
		setOpenId(null);
	}, [firstId]);

	if (requests.length === 0) {
		return <p className="px-1 py-2 text-2xs text-muted-foreground">现在没有需要你处理的事。</p>;
	}

	return (
		<ul className="space-y-2">
			{requests.map((request, index) => {
				const modal = needsModal(request);
				const open = !modal && request.requestId === activeId;
				return (
					<li key={request.requestId}>
						{open ? (
							<InteractionCard
								key={request.requestId}
								request={request}
								onAnswer={(value: UiAnswer) => answer(value)}
							/>
						) : (
							<div className="flex items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-2xs">
								<button
									type="button"
									className="minds-pressable min-w-0 flex-1 text-left hover:underline"
									onClick={() =>
										modal ? setModalRequestId(request.requestId) : setOpenId(request.requestId)
									}
								>
									<span className="mr-1.5 text-muted-foreground">{index + 1}.</span>
									{request.kind === "open-url" ? "需要你在浏览器里完成" : request.title}
								</button>
								{modal && (
									<button
										type="button"
										className="minds-pressable shrink-0 rounded-md border border-border px-2 py-0.5 hover:bg-accent"
										onClick={() => setModalRequestId(request.requestId)}
									>
										处理
									</button>
								)}
							</div>
						)}
					</li>
				);
			})}
		</ul>
	);
}

/** What the agent is doing right now: its tool calls and its subagents. */
function ExecutionView() {
	const toolCalls = useConversationStore((state) => state.toolCalls);
	const latestTurn = useConversationStore((state) => state.turns.at(-1)?.id);
	const subagents = useConversationStore((state) => state.subagents);
	const sessionTitle = useConversationStore((state) => state.sessionTitle);
	const phase = useConversationStore((state) => state.phase);
	const subagentGate = useCapability("subagents");
	const toolGate = useCapability("toolCalls");

	return (
		<div className="space-y-3">
			<TurnInspector />
			{subagentGate.enabled ? (
				<SubagentPanel subagents={subagents} taskTitle={sessionTitle} taskPhase={phase} />
			) : (
				<p className="text-2xs text-muted-foreground">{subagentGate.reason}</p>
			)}
			{toolGate.enabled ? (
				<ToolCallList
					calls={toolCalls.filter((call) =>
						latestTurn ? call.turnId === latestTurn : call.turnId === null,
					)}
				/>
			) : (
				<p className="text-2xs text-muted-foreground">{toolGate.reason}</p>
			)}
		</div>
	);
}

function UsageView() {
	const usage = useConversationStore((state) => state.usage);
	const sessionId = useConversationStore((state) => state.sessionId);
	// A finished turn is what changes the context pressure, so it re-reads the
	// runtime's account even though the session id has not moved.
	const { stats, failed, loading, refresh } = useSessionStats(sessionId, usage.turns);
	return (
		<UsagePanel usage={usage} stats={stats} failed={failed} loading={loading} onRefresh={refresh} />
	);
}
