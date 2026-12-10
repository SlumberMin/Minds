/**
 * Trace view: two-panel layout with trace list on the left and detail on
 * the right. This is the entry point for the trace feature (B1).
 */
import "./trace.css";
import { TraceDetail } from "./trace-detail";
import { TraceList } from "./trace-list";

export function TraceView() {
	return (
		<div className="trace-view">
			<aside className="trace-view__sidebar">
				<TraceList />
			</aside>
			<main className="trace-view__main">
				<TraceDetail />
			</main>
		</div>
	);
}
