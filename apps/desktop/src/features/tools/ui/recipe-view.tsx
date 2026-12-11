import { Button } from "@minds/ui";
import { Play, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { executeRecipe, listRecipes, type RecipeSummary } from "../api/tools-api";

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
			const items = await listRecipes();
			setRecipes(items);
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
			const inputs = JSON.parse(inputsText) as Record<string, unknown>;
			const res = await executeRecipe(selected.id, inputs);
			setResult(res);
		} catch (err) {
			setResult({ error: String(err) });
		} finally {
			setRunning(false);
		}
	};

	return (
		<div className="flex h-full min-h-0">
			<div className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex items-center justify-between border-b p-3">
					<h2 className="text-sm font-semibold">配方列表</h2>
					<Button
						type="button"
						size="lg"
						variant="ghost"
						icon={<RefreshCw size={13} aria-hidden="true" />}
						onClick={() => void refresh()}
					>
						刷新
					</Button>
				</div>
				<div className="flex-1 overflow-y-auto">
					{loading && recipes.length === 0 ? (
						<p className="p-4 text-2xs text-muted-foreground">加载中…</p>
					) : recipes.length === 0 ? (
						<p className="p-4 text-2xs text-muted-foreground">
							{error ? `加载失败：${error}` : "暂无配方"}
						</p>
					) : (
						<div className="flex flex-col gap-1 p-2">
							{recipes.map((recipe) => (
								<button
									type="button"
									key={recipe.id}
									onClick={() => {
										setSelectedId(recipe.id);
										setResult(null);
									}}
									className={`flex flex-col items-start gap-1 rounded-lg border p-2.5 text-left transition-colors hover:bg-accent ${
										selectedId === recipe.id ? "border-primary bg-accent" : "border-border"
									}`}
								>
									<span className="text-sm font-medium">{recipe.name}</span>
									<span className="text-2xs text-muted-foreground">{recipe.description}</span>
									<span className="text-2xs text-muted-foreground">
										{recipe.stepCount} 步 · v{recipe.version}
									</span>
								</button>
							))}
						</div>
					)}
				</div>
			</div>

			<div className="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
				{!selected ? (
					<div className="flex flex-1 items-center justify-center text-sm text-muted-foreground">
						选择一个配方查看详情
					</div>
				) : (
					<>
						<div className="flex flex-col gap-1">
							<h2 className="text-lg font-semibold">{selected.name}</h2>
							<p className="text-sm text-muted-foreground">{selected.description}</p>
							<span className="text-2xs text-muted-foreground">
								v{selected.version} · {selected.stepCount} 步
							</span>
						</div>

						<div className="flex flex-col gap-2 rounded-lg border p-4">
							<h3 className="text-sm font-medium">输入参数（JSON）</h3>
							<textarea
								className="min-h-20 w-full rounded border bg-background p-2 font-mono text-xs"
								value={inputsText}
								onChange={(e) => setInputsText(e.target.value)}
								spellCheck={false}
							/>
							<Button
								type="button"
								size="lg"
								icon={<Play size={13} aria-hidden="true" />}
								onClick={() => void handleRun()}
								disabled={running}
							>
								{running ? "执行中…" : "运行配方"}
							</Button>
						</div>

						{result !== null && (
							<div className="flex flex-col gap-2 rounded-lg border p-4">
								<h3 className="text-sm font-medium">执行结果</h3>
								<pre className="max-h-60 overflow-auto rounded bg-accent p-3 text-xs">
									{JSON.stringify(result, null, 2)}
								</pre>
							</div>
						)}
					</>
				)}
			</div>
		</div>
	);
}
