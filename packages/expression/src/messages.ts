import type { AgentExpression } from "./protocol";

/**
 * Copy lives apart from motion: the same animation can say different things,
 * and a real message (an error text, a test summary) always wins over the pool.
 */
export const MESSAGE_POOLS: Readonly<Record<AgentExpression, readonly string[]>> = {
	greeting: ["你好，我在这里。", "很高兴见到你。", "今天想做点什么？", "你好，我是 MINDS。"],
	thinking: ["让我想想。", "我正在分析。", "让我仔细看看。", "等一下，我有一个想法。"],
	working: ["正在处理。", "我开始执行了。", "正在检查项目。"],
	success: ["完成了。", "搞定。", "这次非常顺利。"],
	celebrate: ["太棒了！", "漂亮，这个问题解决得很干净。", "这次值得庆祝一下。"],
	attention: ["需要你确认一下。", "这里需要你做个决定。", "这一步暂时无法继续。"],
	error: ["发生了一个问题。", "操作没有成功。", "需要进一步检查。"],
	idle: ["我准备好了。", "随时可以继续。", "需要我做什么？"],
};

/** Deterministic pick so a re-render never swaps the sentence under the reader. */
export function pickMessage(expression: AgentExpression, seed: number): string {
	const pool = MESSAGE_POOLS[expression];
	const index = Math.abs(Math.floor(seed)) % pool.length;
	return pool[index] ?? "";
}

/** The message to show: the event's own text first, then the pool. */
export function messageFor(expression: AgentExpression, own: string | null, seed: number): string {
	return own && own.trim().length > 0 ? own : pickMessage(expression, seed);
}
