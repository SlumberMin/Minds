import { useCallback, useEffect, useState } from "react";
import {
	type AgentSummary,
	type AgentsSnapshot,
	agentsSetDisabled,
	agentsSnapshot,
	isTauriHost,
} from "../../../bridge";

const SOURCE_LABEL: Record<string, string> = {
	bundled: "内置",
	user: "用户",
	project: "项目",
};

/**
 * Agent definitions are files owned by OMP. This section only reads the same
 * directories OMP discovers and toggles `task.disabledAgents`; it never writes
 * an agent file or overrides OMP's project > user > bundled precedence.
 */
export function AgentsSection() {
	const [snapshot, setSnapshot] = useState<AgentsSnapshot | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	const load = useCallback(async () => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await agentsSnapshot(null));
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	}, []);

	useEffect(() => {
		if (isTauriHost) void load();
	}, [load]);

	const toggle = async (name: string) => {
		const current = snapshot?.disabled ?? [];
		const next = current.includes(name)
			? current.filter((item) => item !== name)
			: [...current, name];
		setBusy(true);
		setError(null);
		try {
			await agentsSetDisabled(next);
			await load();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
			setBusy(false);
		}
	};

	return (
		<section className="border-b border-border px-4 py-4">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					自定义助手
				</h2>
				<span className="text-2xs text-muted-foreground">{snapshot?.agents.length ?? "—"}</span>
				<button
					type="button"
					disabled={busy || !isTauriHost}
					className="ml-auto rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
					onClick={() => void load()}
				>
					刷新
				</button>
			</div>
			<p className="mb-2 text-2xs leading-relaxed text-muted-foreground">
				助手定义来自文件（项目 &gt; 用户 &gt; 内置）；停用后 AI 引擎不再加载它 ，不改动定义文件。
			</p>
			{error && (
				<p role="alert" className="mb-2 text-2xs text-foreground">
					{error}
				</p>
			)}
			{!isTauriHost && (
				<p className="mb-2 text-2xs text-muted-foreground">浏览器预览不读取本机 OMP 配置。</p>
			)}
			{busy && snapshot === null && (
				<p className="py-2 text-2xs text-muted-foreground">正在读取…</p>
			)}
			{snapshot?.agents.length === 0 && (
				<p className="py-2 text-2xs text-muted-foreground">
					还没有自定义助手。你可以在项目或用户目录里用文件定义一个。
				</p>
			)}
			<ul className="divide-y divide-border/60">
				{snapshot?.agents.map((agent) => (
					<AgentRow
						key={`${agent.source}:${agent.name}`}
						agent={agent}
						disabled={snapshot.disabled.includes(agent.name)}
						busy={busy}
						onToggle={() => void toggle(agent.name)}
					/>
				))}
			</ul>
			{snapshot && snapshot.warnings.length > 0 && (
				<div className="mt-2 space-y-0.5">
					{[...new Set(snapshot.warnings)].map((warning) => (
						<p key={warning} className="text-2xs text-muted-foreground">
							警告：{warning}
						</p>
					))}
				</div>
			)}
		</section>
	);
}

function AgentRow({
	agent,
	disabled,
	busy,
	onToggle,
}: {
	agent: AgentSummary;
	disabled: boolean;
	busy: boolean;
	onToggle: () => void;
}) {
	const detail = agent.model.length > 0 ? `模型 ${agent.model.join(", ")}` : "";
	return (
		<li className="flex items-center gap-3 py-1.5">
			<div className="min-w-0 flex-1">
				<div className="flex items-baseline gap-2">
					<span className="truncate text-2xs">{agent.name}</span>
					<span className="shrink-0 text-2xs text-muted-foreground">
						{SOURCE_LABEL[agent.source] ?? agent.source}
					</span>
					{disabled && <span className="shrink-0 text-2xs text-muted-foreground">已禁用</span>}
				</div>
				<p className="truncate text-2xs text-muted-foreground" title={agent.description}>
					{agent.description || agent.filePath}
				</p>
				{detail && <p className="truncate font-mono text-2xs text-muted-foreground">{detail}</p>}
			</div>
			<button
				type="button"
				disabled={busy || !isTauriHost}
				aria-pressed={!disabled}
				className="shrink-0 rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
				onClick={onToggle}
			>
				{disabled ? "启用" : "禁用"}
			</button>
		</li>
	);
}
