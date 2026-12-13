import { useEffect, useState } from "react";
import { readTurnPolicy, type TurnPolicy } from "../../../bridge/turn-policy";
import { useConversationStore } from "../../conversation/model/conversation-store";
import type { ToolCallEntry } from "../../conversation/model/tool-call-state";
import { turnChangedFiles } from "../../conversation/model/turn-changes";

const TASKS: Record<string, string> = {
	general: "问答",
	review: "审查",
	explore: "查证",
	implement: "实现",
	debug: "排障",
	refactor: "重构",
	docs: "文档",
	ops: "环境与构建",
};
const SOURCES: Record<string, string> = {
	"repo-map": "代码地图",
	"memory:project": "项目记忆",
	"memory:global": "全局记忆",
};
const CLAIMS: Record<string, string> = {
	TestsPass: "测试",
	FileChanged: "文件改动",
	NoUnrelatedChange: "修改范围",
	BehaviorReproduced: "问题复现",
	BuildOk: "构建",
	LintClean: "静态检查",
};
const STATUS = { missing: "未验证", satisfied: "有证据", contradicted: "与证据不符" };

type State = { key: string; result: TurnPolicy | null | "failed" };
function usePolicy(sessionId: string | null, turnId: string | undefined, stage: string) {
	const [retry, setRetry] = useState(0);
	const [state, setState] = useState<State | null>(null);
	const key = JSON.stringify([sessionId, turnId, stage, retry]);
	useEffect(() => {
		if (!sessionId || !turnId) return;
		let stale = false;
		void readTurnPolicy(sessionId).then(
			(data) => {
				if (!stale) setState({ key, result: data?.turnId === turnId ? data : null });
			},
			() => {
				if (!stale) setState({ key, result: "failed" });
			},
		);
		return () => {
			stale = true;
		};
	}, [sessionId, turnId, key]);
	return {
		result: state?.key === key ? state.result : undefined,
		reload: () => setRetry((n) => n + 1),
	};
}

function intentOf(call: ToolCallEntry): string | null {
	const input = call.input;
	if (!input || typeof input !== "object" || Array.isArray(input)) return null;
	const intent = input._i ?? input.intent;
	return typeof intent === "string" && intent.trim() ? intent.trim().slice(0, 180) : null;
}

export function PolicyFacts({ data }: { data: TurnPolicy }) {
	const included = data.sources.filter((layer) => layer.kept > 0);
	return (
		<>
			<p className="text-foreground">
				{TASKS[data.kind] ?? data.kind}
				{data.inherited ? " · 沿用上轮" : ""}
				<span className="ml-2 text-muted-foreground">本轮附加约 {data.addedTokens} tokens</span>
			</p>
			{data.model && (
				<p>
					开始时模型 · {data.model.modelId}（{data.model.provider}） ·{" "}
					{data.model.selected ? "与本会话所选模型一致" : "引擎当前配置，选择原因未记录"}
				</p>
			)}
			<details className="min-w-0">
				<summary className="cursor-pointer text-foreground">
					上下文 · {included.length} 个来源
				</summary>
				<ul className="mt-1 space-y-1">
					{data.sources.map((layer) => (
						<li key={layer.name}>
							{SOURCES[layer.name] ?? layer.name} · 采用 {layer.kept} 条，约 {layer.tokens} tokens
							{layer.dropped ? `，略过 ${layer.dropped} 条` : ""}
						</li>
					))}
					{included.length === 0 && <li>未附加项目地图或记忆。</li>}
					{data.capabilities.length > 0 && (
						<li>匹配的能力提示：{data.capabilities.join("、")}（不代表已调用）</li>
					)}
				</ul>
			</details>
			{data.expected.length > 0 && (
				<div>
					<p className="font-medium text-foreground">验收依据</p>
					<ul className="mt-1 space-y-1">
						{data.expected.map((claim) => {
							const verdict = data.verdicts.find((v) => v.claim === claim);
							return (
								<li key={claim}>
									{CLAIMS[claim] ?? claim} · {verdict ? STATUS[verdict.status] : "暂无证据"}
									{verdict?.detail && <span className="block">{verdict.detail}</span>}
								</li>
							);
						})}
					</ul>
				</div>
			)}
		</>
	);
}

/** Only current, observable facts. Never infer a tool rationale or a
 * successful check from a model response or a missing warning. */
export function TurnInspector() {
	const sessionId = useConversationStore((s) => s.sessionId);
	const model = useConversationStore((s) => s.model);
	const turn = useConversationStore((s) => s.turns.at(-1));
	const calls = useConversationStore((s) => s.toolCalls);
	const goal = useConversationStore(
		(s) => s.messages.findLast((m) => m.role === "user" && m.turnId === turn?.id)?.text,
	);
	const { result, reload } = usePolicy(sessionId, turn?.id, turn?.status ?? "running");
	if (!turn || !sessionId)
		return <p className="text-2xs text-muted-foreground">发送任务后，这里会显示执行依据。</p>;
	const current = calls.filter((c) => c.turnId === turn.id);
	const files = turnChangedFiles(current.map((call) => ({ kind: "tool", call })));
	const active = current.findLast((c) => c.phase !== "finished") ?? current.at(-1);
	const reason = active ? intentOf(active) : null;
	return (
		<section
			aria-label="本轮执行依据"
			className="space-y-2 break-words border-b border-border pb-3 text-2xs leading-relaxed text-muted-foreground"
		>
			{goal && (
				<p className="line-clamp-3 text-xs font-medium text-foreground" title={goal}>
					{goal}
				</p>
			)}
			{result === undefined ? (
				<p role="status">正在读取本轮策略…</p>
			) : result === "failed" ? (
				<p role="alert">
					策略读取失败。
					<button type="button" className="underline" onClick={reload}>
						重试
					</button>
				</p>
			) : result === null ? (
				<p>此轮没有可用的策略记录。</p>
			) : (
				<PolicyFacts data={result} />
			)}
			{model && (!result || result === "failed" || !result.model) && (
				<p>
					会话模型 · {model.modelName || model.modelId}（{model.provider}）
				</p>
			)}
			{active && (
				<p>
					{active.phase === "finished" ? "最近调用" : "当前调用"} · {active.tool}
					{reason ? ` · ${reason}` : ""}
				</p>
			)}
			{files.length ? (
				<details>
					<summary className="cursor-pointer text-foreground">
						写入工具报告 · {files.length} 个路径
					</summary>
					<ul className="mt-1 space-y-1 font-mono">
						{files.map((path) => (
							<li key={path} className="break-all">
								{path}
							</li>
						))}
					</ul>
				</details>
			) : (
				<p>未观察到成功写入的文件路径。</p>
			)}
		</section>
	);
}
