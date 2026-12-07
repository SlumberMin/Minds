import type { UiRequest } from "@minds/runtime-contract";

/** Fixed positions for the decoration pips: slot N is the Nth pip. */
const PIPS = [1, 2, 3, 4] as const;

/** A short, human label for a queued request. */
export function queuedLabel(request: UiRequest): string {
	switch (request.kind) {
		case "approval":
			return `审批 · ${request.tool}`;
		case "select":
			return "选择";
		case "confirm":
			return "确认";
		case "input":
			return "输入";
		case "editor":
			return "编辑";
		case "ask":
			return "提问";
		case "form":
			return "表单";
		case "open-url":
			return "登录";
	}
}

/**
 * Queue indicator shown above the active card.
 *
 * The runtime blocks on one request at a time, but it can raise several in a
 * burst (for example a denied tool followed by another). Showing how many are
 * waiting stops the user from thinking the card is the last one.
 */
export function QueueIndicator({ requests }: { requests: readonly UiRequest[] }) {
	if (requests.length <= 1) return null;

	const remaining = requests.length - 1;
	return (
		<div className="mb-1.5 flex items-center gap-1.5 text-2xs text-muted-foreground">
			<span aria-hidden="true" className="inline-flex gap-0.5">
				{/* Shapes, not colours: one filled pip per waiting item, capped. */}
				{PIPS.slice(0, Math.min(remaining, PIPS.length)).map((pip) => (
					<span
						key={pip}
						className="inline-block size-1 rounded-full border border-muted-foreground"
					/>
				))}
			</span>
			<span>
				还有 {remaining} 项待处理
				{requests[1] ? `（下一个：${queuedLabel(requests[1])}）` : ""}
			</span>
		</div>
	);
}
