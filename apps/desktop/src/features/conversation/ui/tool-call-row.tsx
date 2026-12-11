import { Check, CircleAlert, Pause, X } from "lucide-react";
import { capabilityLabel } from "../model/capability-label";
import type { ToolCallEntry } from "../model/tool-call-state";
import { formatDuration, toolDuration, toolTarget } from "../model/tool-target";

/**
 * One tool call, on one line.
 *
 * The line answers three questions in a fixed order: did it work, what did it
 * touch, and how long did it take. Anything the runtime did not report is left
 * out — a missing target means no target, not a placeholder.
 *
 * The row draws no frame and no padding: the container that puts it on screen
 * owns both, so a row inside a bordered card does not end up with a second
 * border inside the first.
 */
export function ToolCallRow({ call }: { call: ToolCallEntry }) {
	const waiting = call.phase === "requires-action";
	const running = call.phase === "started" || call.phase === "updated";
	const failed = call.phase === "finished" && (call.error !== null || (call.exitCode ?? 0) !== 0);
	const target = toolTarget(call.input);
	const duration = toolDuration(call.startedAt, call.finishedAt);
	const capability = capabilityLabel(call.tool, call.input);

	return (
		<div className="flex min-h-5 items-center gap-2 text-2xs tabular-nums">
			<StatusMark running={running} waiting={waiting} failed={failed} />
			<span className="shrink-0 font-mono text-foreground">{call.tool}</span>
			{capability && <span className="shrink-0 text-muted-foreground">{capability}</span>}
			{target && (
				<span className="min-w-0 flex-1 truncate font-mono text-muted-foreground" title={target}>
					{target}
				</span>
			)}
			{!target && <span className="min-w-0 flex-1" />}
			{duration !== null && (
				<span
					className="shrink-0 font-mono text-muted-foreground"
					title="由本机观测到的耗时，不是 AI 引擎上报的"
				>
					{formatDuration(duration)}
				</span>
			)}
			{call.exitCode !== null && call.exitCode !== 0 && (
				<span className="shrink-0 font-mono text-muted-foreground">exit {call.exitCode}</span>
			)}
			{waiting && <span className="shrink-0 text-muted-foreground">等待审批</span>}
			{running && <span className="shrink-0 text-muted-foreground">运行中</span>}
		</div>
	);
}

/**
 * Status as shape, not colour.
 *
 * A running call is an outlined dot, a waiting call a pause icon, a finished
 * one a check, a failed one a cross. Colour is added on top, never alone —
 * the state has to survive a monochrome display and a screen reader alike.
 */
function StatusMark({
	running,
	waiting,
	failed,
}: {
	running: boolean;
	waiting: boolean;
	failed: boolean;
}) {
	if (running) {
		return (
			<span aria-hidden="true" className="grid size-3 shrink-0 place-items-center">
				<span className="size-1.5 rounded-full border border-muted-foreground motion-safe:animate-pulse" />
			</span>
		);
	}
	if (waiting) {
		return <Pause size={12} strokeWidth={2} className="shrink-0 text-muted-foreground" />;
	}
	if (failed) {
		return <CircleAlert size={12} strokeWidth={2} className="shrink-0 text-destructive" />;
	}
	return <Check size={12} strokeWidth={2} className="shrink-0 text-muted-foreground" />;
}

/** A failed call with its reason, used under the collapsed row. */
export function ToolCallError({ call }: { call: ToolCallEntry }) {
	if (!call.error) return null;
	return (
		<p role="alert" className="mt-1 flex items-start gap-1 text-2xs text-destructive">
			<X size={12} strokeWidth={2} aria-hidden="true" className="mt-px shrink-0" />
			<span className="min-w-0 break-words">{call.error}</span>
		</p>
	);
}
