import { useEffect, useState } from "react";
import { type BranchTree, forkSession, navigateTree, sessionTree } from "../../../bridge";

interface BranchTreeViewProps {
	sessionId: string;
	/** Called after a branch operation, so the caller can refresh what it shows. */
	onChanged?: () => void | Promise<void>;
	/** Called after a fork, with a note for the user: a fork is a new session. */
	onForked?: () => void;
}

type Phase =
	| { state: "loading" }
	| { state: "ready"; tree: BranchTree }
	| { state: "failed"; message: string };

/** Role markers, because colour alone would not distinguish four roles. */
const ROLE_MARK: Record<string, string> = {
	user: "你",
	assistant: "AI",
	system: "系统",
	toolResult: "工具",
};

/**
 * The conversation as a tree.
 *
 * A rewind-and-reprompt in OMP leaves both answers in the same file, under the
 * same parent. A flat transcript hides that — it looks like the model answered
 * twice. Showing the indentation and marking which side the runtime would
 * continue from is the difference between "the file is confusing" and "there are
 * two branches here".
 */
export function BranchTreeView({ sessionId, onChanged, onForked }: BranchTreeViewProps) {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });
	const [selected, setSelected] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [note, setNote] = useState<string | null>(null);

	useEffect(() => {
		let cancelled = false;
		setPhase({ state: "loading" });
		setSelected(null);
		void (async () => {
			try {
				const tree = await sessionTree(sessionId);
				if (!cancelled) setPhase({ state: "ready", tree });
			} catch (error) {
				if (!cancelled) {
					setPhase({
						state: "failed",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [sessionId]);

	if (phase.state === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center py-4" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取分支…</span>
			</div>
		);
	}

	if (phase.state === "failed") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 px-3 py-4 text-center">
				<p role="alert" className="text-2xs">
					无法读取会话结构。
				</p>
				<p className="text-2xs leading-relaxed text-muted-foreground">{phase.message}</p>
			</div>
		);
	}

	const run = async (action: () => Promise<void>): Promise<void> => {
		setBusy(true);
		setError(null);
		setNote(null);
		try {
			await action();
			// The tree is re-read because a rewind moves the leaf; the old nodes are
			// stale either way.
			const fresh = await sessionTree(sessionId);
			setPhase({ state: "ready", tree: fresh });
			await onChanged?.();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	const { tree } = phase;
	if (tree.nodes.length === 0) {
		return (
			<p className="px-3 py-4 text-center text-2xs text-muted-foreground">这个会话还没有消息。</p>
		);
	}

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<p className="border-b border-border px-3 py-1.5 text-2xs text-muted-foreground">
				{tree.nodes.length} 条消息
				{tree.orphans > 0 && ` · ${tree.orphans} 条缺少父节点`}
				{tree.malformedLines > 0 && ` · ${tree.malformedLines} 行无法解析`}
			</p>
			<ul className="min-h-0 flex-1 overflow-y-auto py-1">
				{tree.nodes.map((node) => {
					const chosen = selected === node.id;
					return (
						<li key={node.id}>
							<button
								type="button"
								aria-pressed={chosen}
								className={
									chosen
										? "flex w-full items-baseline gap-2 bg-accent px-3 py-1 text-left"
										: "flex w-full items-baseline gap-2 px-3 py-1 text-left hover:bg-accent/60"
								}
								style={{ paddingLeft: `${12 + node.depth * 14}px` }}
								onClick={() => setSelected(node.id)}
							>
								<span
									aria-hidden="true"
									className="w-6 shrink-0 font-mono text-2xs text-muted-foreground"
								>
									{node.isLeaf ? "●" : node.onActivePath ? "│" : "◇"}
								</span>
								<span className="w-7 shrink-0 text-2xs">{ROLE_MARK[node.role] ?? node.role}</span>
								<span
									className={
										node.onActivePath
											? "min-w-0 flex-1 truncate text-2xs"
											: "min-w-0 flex-1 truncate text-2xs text-muted-foreground"
									}
								>
									{node.preview || "（空）"}
								</span>
							</button>
						</li>
					);
				})}
			</ul>
			{selected && (
				<div className="flex items-center gap-1.5 border-t border-border px-3 py-1.5">
					<button
						type="button"
						disabled={busy}
						title="把对话移回这条消息，之后可以换个说法重来；原来那条分支会留在文件里"
						className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						onClick={() => void run(() => navigateTree(sessionId, selected, false))}
					>
						回到这里
					</button>
					<button
						type="button"
						disabled={busy}
						title="复制到这条消息为止的对话，另存为一个新会话"
						className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						onClick={() =>
							void run(async () => {
								await forkSession(sessionId, selected);
								// A fork writes a *new* session file, so the tree shown here
								// (which describes the current one) is unchanged by design.
								// Say so, and let the caller switch to it.
								onForked?.();
								setNote("已另存为新会话，可在上面的「会话」列表里找到。");
							})
						}
					>
						从这里分叉
					</button>
				</div>
			)}
			{note && (
				<p role="status" className="border-t border-border px-3 py-1 text-2xs">
					{note}
				</p>
			)}
			{error && (
				<p role="alert" className="border-t border-destructive/40 px-3 py-1 text-2xs">
					{error}
				</p>
			)}
			<p className="border-t border-border px-3 py-1.5 text-2xs leading-relaxed text-muted-foreground">
				● 当前末尾 · │ 在当前路径上 · ◇ 另一条分支
			</p>
		</div>
	);
}
