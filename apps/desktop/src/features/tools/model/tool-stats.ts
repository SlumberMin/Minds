import type { ToolExecution } from "./tools-store";
export function toolStats(executions: ToolExecution[]) {
	const grouped = new Map<string, ToolExecution[]>();
	for (const exec of executions) {
		const list = grouped.get(exec.toolId) ?? [];
		list.push(exec);
		grouped.set(exec.toolId, list);
	}
	return Array.from(grouped, ([toolId, execs]) => {
		const durations = execs.map((e) => e.durationMs).sort((a, b) => a - b);
		const success = execs.filter((e) => e.status === "success").length;
		return {
			toolId,
			count: execs.length,
			avgMs: Math.round(durations.reduce((a, b) => a + b, 0) / durations.length),
			p95Ms: durations[Math.ceil(durations.length * 0.95) - 1],
			successRate: Math.round((success / execs.length) * 100),
		};
	});
}
