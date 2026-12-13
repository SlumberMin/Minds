import { Button } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { useTraceStore } from "../model/trace-store";
import { ReliabilityView } from "./reliability-view";
import { TraceList } from "./trace-list";
import "./trace.css";

export function TraceView() {
	const [report, setReport] = useState(false);
	const [revision, setRevision] = useState(0);
	const refresh = useTraceStore((s) => s.refresh);
	const loading = useTraceStore((s) => s.loading);
	useEffect(() => {
		if (!report) void refresh();
	}, [report, refresh]);

	return (
		<section className="trace-view" aria-label="运行记录">
			<header className="flex flex-wrap items-center justify-between gap-3 px-6 py-4">
				<div className="flex flex-col gap-1">
					<h1 className="text-xl font-semibold">运行记录</h1>
					<p className="text-xs text-muted-foreground">
						{report
							? "查看所有已记录的对话轮次、用量和出错原因。"
							: "每条记录对应一轮对话。选中一条，查看做了什么、用了多久、哪一步出错。"}
					</p>
				</div>
				<Button
					variant="ghost"
					disabled={!report && loading}
					icon={<RefreshCw size={14} strokeWidth={1.5} aria-hidden="true" />}
					onClick={() => (report ? setRevision((v) => v + 1) : void refresh())}
				>
					{!report && loading ? "刷新中…" : "刷新"}
				</Button>
			</header>
			<nav aria-label="运行记录视图" className="trace-views">
				<button type="button" aria-pressed={!report} onClick={() => setReport(false)}>
					最近记录
				</button>
				<button type="button" aria-pressed={report} onClick={() => setReport(true)}>
					全部统计
				</button>
			</nav>
			{report ? <ReliabilityView key={revision} /> : <TraceList />}
		</section>
	);
}
