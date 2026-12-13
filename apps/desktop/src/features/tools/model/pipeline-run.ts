/**
 * Front-end pipeline runner: orders nodes by their edges (Kahn topological
 * sort) and executes them one by one, passing each node's upstream outputs
 * as `input` (single upstream) or `inputs` (several upstreams).
 */

export interface RunNode {
	id: string;
	toolId: string;
}

export interface RunEdge {
	from: string;
	to: string;
}

export type NodeRunStatus = "pending" | "running" | "done" | "failed" | "skipped";

/** Returns node ids in execution order, or null when the graph has a cycle. */
export function topoOrder(nodes: RunNode[], edges: RunEdge[]): string[] | null {
	const indegree = new Map(nodes.map((n) => [n.id, 0]));
	for (const e of edges) indegree.set(e.to, (indegree.get(e.to) ?? 0) + 1);
	const queue = nodes.filter((n) => indegree.get(n.id) === 0).map((n) => n.id);
	const order: string[] = [];
	while (queue.length > 0) {
		const id = queue.shift() as string;
		order.push(id);
		for (const e of edges) {
			if (e.from !== id) continue;
			const left = (indegree.get(e.to) ?? 0) - 1;
			indegree.set(e.to, left);
			if (left === 0) queue.push(e.to);
		}
	}
	return order.length === nodes.length ? order : null;
}

export async function runPipeline(
	nodes: RunNode[],
	edges: RunEdge[],
	exec: (toolId: string, args: Record<string, unknown>) => Promise<unknown>,
	onStatus: (nodeId: string, status: NodeRunStatus, detail?: string) => void,
): Promise<{ ok: boolean; message: string }> {
	const order = topoOrder(nodes, edges);
	if (!order) return { ok: false, message: "步骤之间形成了循环，请移除重复连接的步骤后重试。" };
	const outputs = new Map<string, unknown>();
	const byId = new Map(nodes.map((n) => [n.id, n]));
	for (const id of order) onStatus(id, "pending");
	for (let i = 0; i < order.length; i++) {
		const id = order[i] as string;
		const node = byId.get(id) as RunNode;
		const upstream = edges.filter((e) => e.to === id).map((e) => outputs.get(e.from));
		const args: Record<string, unknown> =
			upstream.length === 0
				? {}
				: upstream.length === 1
					? { input: upstream[0] }
					: { inputs: upstream };
		onStatus(id, "running");
		try {
			outputs.set(id, await exec(node.toolId, args));
			onStatus(id, "done");
		} catch (error) {
			const message = error instanceof Error ? error.message : String(error);
			onStatus(id, "failed", message);
			for (const rest of order.slice(i + 1)) onStatus(rest, "skipped");
			return { ok: false, message: `第 ${i + 1} 步运行失败。${message}` };
		}
	}
	return { ok: true, message: `已完成 ${order.length} 个步骤。` };
}
