import { Activity, AlertCircle, CheckCircle2, Clock, HeartPulse } from "lucide-react";
import type { ReactNode } from "react";
import { useMemo } from "react";

import { useToolsStore } from "../model/tools-store";

import type { BadgeTone } from "./kit";
import { Badge, EmptyState, formatMs, Page, PageHeader, Section, StatCard } from "./kit";

type Health = "healthy" | "degraded" | "unhealthy" | "unknown";

const META: Record<Health, { label: string; tone: BadgeTone; icon: ReactNode }> = {
	healthy: { label: "健康", tone: "primary", icon: <CheckCircle2 size={14} aria-hidden="true" /> },
	degraded: { label: "降级", tone: "neutral", icon: <Clock size={14} aria-hidden="true" /> },
	unhealthy: { label: "异常", tone: "danger", icon: <AlertCircle size={14} aria-hidden="true" /> },
	unknown: { label: "未知", tone: "muted", icon: <Activity size={14} aria-hidden="true" /> },
};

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
			let status: Health;
			if (recentExecs.length === 0) status = "unknown";
			else if (errorCount === 0) status = "healthy";
			else if (successCount > errorCount) status = "degraded";
			else status = "unhealthy";
			return { tool, status, totalExecs: toolExecs.length, avgDuration };
		});
	}, [tools, executions]);

	if (healthData.length === 0) {
		return (
			<EmptyState
				icon={<HeartPulse size={18} aria-hidden="true" />}
				title="暂无可监控的工具"
				description="加载工具后，这里会根据最近 10 次执行评估健康度。"
			/>
		);
	}

	const count = (h: Health) => healthData.filter((d) => d.status === h).length;
	const unhealthy = count("unhealthy");

	return (
		<Page>
			<PageHeader
				title="健康"
				description="基于每个工具最近 10 次执行的健康评估。基于声明的静态评估，不代表运行时防护。"
			/>
			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<StatCard label="健康" value={count("healthy")} icon={META.healthy.icon} />
				<StatCard label="降级" value={count("degraded")} icon={META.degraded.icon} />
				<StatCard
					label="异常"
					value={unhealthy}
					tone={unhealthy > 0 ? "danger" : "default"}
					icon={META.unhealthy.icon}
				/>
				<StatCard label="未知" value={count("unknown")} icon={META.unknown.icon} />
			</div>
			<Section title="工具状态" icon={<HeartPulse size={13} aria-hidden="true" />}>
				<ul className="flex flex-col">
					{healthData.map((d) => {
						const meta = META[d.status];
						return (
							<li
								key={d.tool.id}
								className="flex items-center gap-3 rounded-lg px-2 py-2 text-xs transition-colors hover:bg-accent"
							>
								<span
									className={
										d.status === "unhealthy" ? "text-destructive" : "text-muted-foreground"
									}
								>
									{meta.icon}
								</span>
								<span className="min-w-0 flex-1 truncate font-medium">{d.tool.name}</span>
								<Badge tone={meta.tone}>{meta.label}</Badge>
								<span className="w-16 text-right tabular-nums text-muted-foreground">
									{d.totalExecs} 次
								</span>
								<span className="w-16 text-right tabular-nums text-muted-foreground">
									{d.totalExecs > 0 ? formatMs(d.avgDuration) : "—"}
								</span>
							</li>
						);
					})}
				</ul>
			</Section>
		</Page>
	);
}
