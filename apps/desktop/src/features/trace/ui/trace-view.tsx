/**
 * Trace view: two-panel layout with trace list on the left and detail on
 * the right, plus a reliability mode aggregating the whole database
 * (roadmap Phase 5). This is the entry point for the trace feature (B1).
 */
import { useState } from "react";
import "./trace.css";
import { ReliabilityView } from "./reliability-view";
import { TraceDetail } from "./trace-detail";
import { TraceList } from "./trace-list";

type TraceMode = "traces" | "reliability";

export function TraceView() {
	const [mode, setMode] = useState<TraceMode>("traces");

	return (
		<div className="trace-view trace-view--stacked">
			<div className="trace-view__toolbar">
				<div className="trace-view-toggle">
					<button type="button" aria-pressed={mode === "traces"} onClick={() => setMode("traces")}>
						追踪
					</button>
					<button
						type="button"
						aria-pressed={mode === "reliability"}
						onClick={() => setMode("reliability")}
					>
						可靠性
					</button>
				</div>
			</div>
			{mode === "reliability" ? (
				<ReliabilityView />
			) : (
				<div className="trace-view__body">
					<aside className="trace-view__sidebar">
						<TraceList />
					</aside>
					<main className="trace-view__main">
						<TraceDetail />
					</main>
				</div>
			)}
		</div>
	);
}
