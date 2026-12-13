import { executeTool } from "../../../bridge/tools";

export * from "../../../bridge/tools";

/** Keep the session selected at pipeline start for every node. */
export function pipelineExecutor(sessionId: string | null) {
	return async (toolId: string, args: Record<string, unknown>) => {
		const result = await executeTool(toolId, args, sessionId);
		if (result.status.type !== "success") {
			const detail = result.content.find((item) => item.type === "text");
			throw new Error(detail?.text ?? result.status.type);
		}
		return result;
	};
}
