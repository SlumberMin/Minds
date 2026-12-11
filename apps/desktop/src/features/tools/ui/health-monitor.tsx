import { Activity, AlertCircle, CheckCircle2, Clock } from "lucide-react";
import { useMemo } from "react";

import { useToolsStore } from "../model/tools-store";

export function HealthMonitor() {
	const tools = useToolsStore((s) => s.tools);
	const executions = useToolsStore((s) => s.executions);

	const healthData = useMemo(() => {
		return tools.map((tool) => {
			const toolExecs = executions.filter((e) => e.toolId === tool.id);
			const recentExecs = toolExecs.slice(0, 10);

			const successCount = recentExecs.filter((e) => e.status === "success").length;
			const errorCount = recentExecs.filter((e) => e.status === "error").length;
			const avgDuration =
				recentExecs.length > 0
					? Math.round(recentExecs.reduce((sum, e) => sum + e.durationMs, 0) / recentExecs.length)
					: 0;

			let status: "healthy" | "degraded" | "unhealthy" | "unknown";
			if (recentExecs.length === 0) {
				status = "unknown";
			} else if (errorCount === 0) {
				status = "healthy";
			} else if (successCount > errorCount) {
				status = "degraded";
			} else {
				status = "unhealthy";
			}

			return {
				tool,
				status,
				totalExecs: toolExecs.length,
				recentSuccess: successCount,
				recentErrors: errorCount,
				avgDuration,
			};
		});
	}, [tools, executions]);

	const healthy = healthData.filter((h) => h.status === "healthy").length;
	const degraded = healthData.filter((h) => h.status === "degraded").length;
	const unhealthy = healthData.filter((h) => h.status === "unhealthy").length;
	const unknown = healthData.filter((h) => h.status === "unknown").length;

	const statusIcon = (status: string) => {
		switch (status) {
			case "healthy":
				return <CheckCircle2 size={16} className="text-green-600" aria-hidden="true" />;
			case "degraded":
				return <Clock size={16} className="text-yellow-600" aria-hidden="true" />;
			case "unhealthy":
				return <AlertCircle size={16} className="text-red-600" aria-hidden="true" />;
			default:
				return <Activity size={16} className="text-muted-foreground" aria-hidden="true" />;
		}
	};

	const statusLabel = (status: string) => {
		switch (status) {
			case "healthy":
				return "健康";
			case "degraded":
				return "降级";
			case "unhealthy":
				return "异常";
			default:
				return "未知";
		}
	};

	return (
		<div className="flex flex-col gap-4 p-4">
			<h2 className="text-lg font-semibold">健康监控</h2>

			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<div className="flex flex-col gap-1 rounded-lg border border-green-200 p-3">
					<span className="text-2xs text-green-600">健康</span>
					<span className="text-xl font-semibold text-green-600">{healthy}</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border border-yellow-200 p-3">
					<span className="text-2xs text-yellow-600">降级</span>
					<span className="text-xl font-semibold text-yellow-600">{degraded}</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border border-red-200 p-3">
					<span className="text-2xs text-red-600">异常</span>
					<span className="text-xl font-semibold text-red-600">{unhealthy}</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">未知</span>
					<span className="text-xl font-semibold">{unknown}</span>
				</div>
			</div>

			<div className="flex flex-col gap-2">
				{healthData.map((data) => (
					<div key={data.tool.id} className="flex items-center gap-3 rounded-lg border p-3">
						{statusIcon(data.status)}
						<div className="min-w-0 flex-1">
							<span className="block truncate text-sm font-medium">{data.tool.name}</span>
							<span className="text-xs text-muted-foreground">{statusLabel(data.status)}</span>
						</div>
						<div className="flex items-center gap-4 text-xs text-muted-foreground">
							<span>{data.totalExecs} 次执行</span>
							<span>平均 {data.avgDuration}ms</span>
						</div>
					</div>
				))}
			</div>
		</div>
	);
}
