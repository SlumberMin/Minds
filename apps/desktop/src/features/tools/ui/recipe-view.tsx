import { Button } from "@minds/ui";
import { AlertTriangle, Braces, ClipboardList, Play, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { executeRecipe, listRecipes, type RecipeSummary } from "../api/tools-api";

import { Badge, EmptyState, Page, PageHeader, Section, SkeletonList } from "./kit";

function isErrorResult(v: unknown): boolean {
	return typeof v === "object" && v !== null && "error" in v;
}

export function RecipeView() {
	const [recipes, setRecipes] = useState<RecipeSummary[]>([]);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [selectedId, setSelectedId] = useState<string | null>(null);
	const [inputsText, setInputsText] = useState("{}");
	const [running, setRunning] = useState(false);
	const [result, setResult] = useState<unknown>(null);

	const refresh = useCallback(async () => {
		setLoading(true);
		setError(null);
		try {
			setRecipes(await listRecipes());
		} catch (err) {
			setError(String(err));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	const selected = recipes.find((r) => r.id === selectedId) ?? null;

	const handleRun = async () => {
		if (!selected) return;
		setRunning(true);
		setResult(null);
		try {
			const parsed: unknown = JSON.parse(inputsText);
			if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
				throw new Error("输入必须是 JSON 对象");
			}
			const inputs = parsed as Record<string, unknown>;
			setResult(await executeRecipe(selected.id, inputs));
		} catch (err) {
			setResult({ error: String(err) });
		} finally {
			setRunning(false);
		}
	};

	const failed = isErrorResult(result);

	return (
		<div className="flex h-full min-h-0 flex-1">
			<aside className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex items-center justify-between gap-2 border-b px-4 py-3">
					<div className="flex min-w-0 flex-col gap-0.5">
						<h2 className="text-sm font-semibold tracking-tight">配方</h2>
						<p className="text-2xs tabular-nums text-muted-foreground">{recipes.length} 个配方</p>
					</div>
					<Button
						type="button"
						size="sm"
						variant="ghost"
						disabled={loading}
						icon={<RefreshCw size={13} aria-hidden="true" />}
						onClick={() => void refresh()}
					>
						刷新
					</Button>
				</div>
				<div className="flex-1 overflow-y-auto">
					{loading && recipes.length === 0 ? (
						<SkeletonList rows={4} />
					) : recipes.length === 0 ? (
						<div className="flex flex-col items-center gap-1 p-6 text-center">
							{error && <AlertTriangle size={16} aria-hidden="true" className="text-destructive" />}
							<p className={`text-xs ${error ? "text-destructive" : "text-muted-foreground"}`}>
								{error ? `加载失败：${error}` : "暂无配方"}
							</p>
						</div>
					) : (
						<ul className="flex flex-col gap-0.5 p-2">
							{recipes.map((recipe) => {
								const active = selectedId === recipe.id;
								return (
									<li key={recipe.id}>
										<button
											type="button"
											aria-current={active ? "true" : undefined}
											onClick={() => {
												setSelectedId(recipe.id);
												setResult(null);
											}}
											className={`flex w-full flex-col gap-0.5 rounded-lg px-2.5 py-2 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
												active ? "bg-[var(--tint-soft)]" : "hover:bg-accent"
											}`}
										>
											<span
												className={`truncate text-sm font-medium ${active ? "text-[var(--tint)]" : ""}`}
											>
												{recipe.name}
											</span>
											<span className="truncate text-xs text-muted-foreground">
												{recipe.description}
											</span>
											<span className="text-2xs tabular-nums text-muted-foreground">
												{recipe.stepCount} 步 v{recipe.version}
											</span>
										</button>
									</li>
								);
							})}
						</ul>
					)}
				</div>
			</aside>

			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
				{!selected ? (
					<EmptyState
						icon={<ClipboardList size={18} aria-hidden="true" />}
						title="选择一个配方"
						description="配方是预先编排好的多步工具调用，选中后可填写输入并运行。"
					/>
				) : (
					<Page>
						<PageHeader
							title={selected.name}
							description={selected.description}
							actions={
								<Button
									type="button"
									size="md"
									icon={<Play size={13} aria-hidden="true" />}
									onClick={() => void handleRun()}
									disabled={running}
								>
									{running ? "执行中…" : "运行配方"}
								</Button>
							}
						/>
						<div className="flex gap-1.5">
							<Badge tone="muted">v{selected.version}</Badge>
							<Badge tone="neutral">
								<span className="tabular-nums">{selected.stepCount} 步</span>
							</Badge>
						</div>
						<Section title="输入参数" icon={<Braces size={13} aria-hidden="true" />}>
							<div className="overflow-hidden rounded-lg border bg-muted focus-within:border-ring focus-within:ring-2 focus-within:ring-ring/30">
								<div className="border-b px-3 py-1.5 text-2xs text-muted-foreground">JSON</div>
								<textarea
									aria-label="输入参数 JSON"
									className="block min-h-24 w-full resize-y bg-transparent p-3 font-mono text-xs leading-relaxed focus:outline-none"
									value={inputsText}
									onChange={(e) => setInputsText(e.target.value)}
									spellCheck={false}
								/>
							</div>
						</Section>
						{result !== null && (
							<Section
								title="执行结果"
								icon={<Play size={13} aria-hidden="true" />}
								actions={
									<Badge tone={failed ? "danger" : "primary"}>{failed ? "失败" : "完成"}</Badge>
								}
							>
								<pre className="max-h-72 overflow-auto rounded-lg bg-muted p-3 font-mono text-xs">
									{JSON.stringify(result, null, 2)}
								</pre>
							</Section>
						)}
					</Page>
				)}
			</div>
		</div>
	);
}
