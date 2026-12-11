import { Button, TextField } from "@minds/ui";
import { Brain, Search } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	listMemories,
	type Memory,
	searchMemories,
	upsertMemory,
} from "../../../bridge";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";

type ScopeKind = "project" | "global";

interface Draft {
	id?: string;
	title: string;
	body: string;
}

const EMPTY: Draft = { title: "", body: "" };

/**
 * Memory list / edit / invalidate (ADR-0024). Every write is an explicit
 * user action; scope is resolved on the host from the workspace id.
 */
export function MemoryView() {
	const activeId = useWorkspaceStore((s) => s.activeId);
	const [kind, setKind] = useState<ScopeKind>(activeId ? "project" : "global");
	const workspaceId = kind === "project" ? activeId : null;
	const [items, setItems] = useState<Memory[]>([]);
	const [query, setQuery] = useState("");
	const [draft, setDraft] = useState<Draft>(EMPTY);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	const refresh = useCallback(async () => {
		if (!isTauriHost) return;
		if (kind === "project" && !workspaceId) {
			setItems([]);
			return;
		}
		try {
			setError(null);
			const q = query.trim();
			setItems(
				q
					? (await searchMemories(workspaceId, q, 50)).map((hit) => hit.memory)
					: await listMemories(workspaceId),
			);
		} catch (e) {
			setError(String(e));
		}
	}, [kind, workspaceId, query]);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	const save = async (invalidate = false) => {
		if (!draft.title.trim() && !invalidate) return;
		setBusy(true);
		try {
			await upsertMemory(workspaceId, { ...draft, invalidate });
			setDraft(EMPTY);
			await refresh();
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	};

	const noProject = kind === "project" && !workspaceId;

	return (
		<div className="mx-auto flex w-full max-w-5xl flex-col gap-5 px-6 py-5 minds-enter">
			<header className="flex items-start justify-between gap-4">
				<div className="flex flex-col gap-0.5">
					<h2 className="text-base font-semibold tracking-tight">记忆</h2>
					<p className="text-xs text-muted-foreground">
						Markdown 为真相源，按项目隔离；失效的记忆保留在磁盘但不再被检索。
					</p>
				</div>
				<fieldset className="m-0 flex gap-1 border-0 p-0" aria-label="记忆范围">
					{(["project", "global"] as const).map((k) => (
						<Button
							key={k}
							type="button"
							size="sm"
							variant={kind === k ? "primary" : "ghost"}
							onClick={() => setKind(k)}
						>
							{k === "project" ? "当前项目" : "全局"}
						</Button>
					))}
				</fieldset>
			</header>

			{noProject ? (
				<p className="text-xs text-muted-foreground">先打开一个工作区，才能管理项目记忆。</p>
			) : (
				<>
					<section className="flex flex-col gap-3 rounded-xl border bg-card p-4 shadow-sm">
						<TextField
							id="memory-title"
							label={draft.id ? "编辑记忆标题" : "新记忆标题"}
							value={draft.title}
							onChange={(e) => setDraft({ ...draft, title: e.target.value })}
						/>
						<label className="flex flex-col gap-1 text-2xs font-medium">
							内容
							<textarea
								className="min-h-24 rounded-lg border bg-background p-2 text-xs font-normal focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
								value={draft.body}
								onChange={(e) => setDraft({ ...draft, body: e.target.value })}
							/>
						</label>
						<div className="flex justify-end gap-2">
							{draft.id && (
								<>
									<Button type="button" size="sm" variant="ghost" onClick={() => setDraft(EMPTY)}>
										取消
									</Button>
									<Button
										type="button"
										size="sm"
										variant="danger"
										disabled={busy}
										onClick={() => void save(true)}
									>
										失效
									</Button>
								</>
							)}
							<Button
								type="button"
								size="sm"
								disabled={busy || !draft.title.trim()}
								onClick={() => void save()}
							>
								{draft.id ? "保存" : "添加"}
							</Button>
						</div>
					</section>

					<div className="flex items-center gap-2">
						<Search size={14} aria-hidden="true" className="text-muted-foreground" />
						<input
							aria-label="检索记忆"
							placeholder="检索记忆（BM25）"
							className="flex-1 rounded-lg border bg-background px-2 py-1 text-xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
							value={query}
							onChange={(e) => setQuery(e.target.value)}
						/>
					</div>

					{error && <p className="text-xs text-destructive">{error}</p>}

					{items.length === 0 ? (
						<div className="flex flex-col items-center gap-2 p-10 text-center text-muted-foreground">
							<Brain size={18} aria-hidden="true" />
							<p className="text-xs">{query ? "没有匹配的记忆" : "还没有记忆"}</p>
						</div>
					) : (
						<ul className="flex flex-col gap-2">
							{items.map((m) => (
								<li key={m.id}>
									<button
										type="button"
										onClick={() => setDraft({ id: m.id, title: m.title, body: m.body })}
										className="flex w-full flex-col gap-1 rounded-xl border bg-card p-3 text-left shadow-sm transition-colors hover:border-ring/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
									>
										<span className="text-xs font-medium">{m.title}</span>
										<span className="line-clamp-2 text-2xs text-muted-foreground">{m.body}</span>
									</button>
								</li>
							))}
						</ul>
					)}
				</>
			)}
		</div>
	);
}
