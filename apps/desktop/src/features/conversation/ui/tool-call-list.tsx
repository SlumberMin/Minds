import type { ToolCallEntry } from "../model/tool-call-state";
import { ToolCallError, ToolCallRow } from "./tool-call-row";

/**
 * The tool calls of the current turn, as a list.
 *
 * Used by the execution panel, where the point is "what has the agent done so
 * far" rather than reading a transcript. Failed calls keep their reason on
 * screen — a failure the user has to expand to see is a failure they may miss.
 */
export function ToolCallList({ calls }: { calls: readonly ToolCallEntry[] }) {
	if (calls.length === 0) {
		return <p className="px-1 py-2 text-2xs text-muted-foreground">这一轮还没有调用工具。</p>;
	}

	return (
		<ul className="space-y-0.5" aria-label="工具调用">
			{calls.map((call) => (
				<li key={call.id} className="px-1.5 py-1">
					<ToolCallRow call={call} />
					<ToolCallError call={call} />
				</li>
			))}
		</ul>
	);
}
