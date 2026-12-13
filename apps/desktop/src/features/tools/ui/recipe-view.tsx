import { Button } from "@minds/ui";
import { ClipboardList, Play, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { useConversationStore } from "../../conversation/model/conversation-store";
import {
	executeRecipe,
	listRecipes,
	type RecipeResult,
	type RecipeSummary,
} from "../api/tools-api";
import { jsonInput } from "../model/tool-inputs";
import { errorText, readTools, useToolsStore } from "../model/tools-store";

import {
	Badge,
	EmptyState,
	Page,
	PageHeader,
	Section,
	SkeletonList,
	SlowNotice,
	TechnicalDetails,
} from "./kit";

export function RecipeView() {
	const sessionId = useConversationStore((s) =>
		s.phase === "idle" || s.phase === "opening" || s.phase === "failed" ? null : s.sessionId,
	);
	const [recipes, setRecipes] = useState<RecipeSummary[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState<string | null>(null);
	const [selectedId, setSelectedId] = useState<string | null>(null);
	const [inputsText, setInputsText] = useState("{}");
	const [running, setRunning] = useState(false);
	const [result, setResult] = useState<RecipeResult | { error: string } | null>(null);

	const refresh = useCallback(async () => {
		setLoading(true);
		setResult(null);
		setError(null);
		try {
			setRecipes(await readTools(listRecipes()));
		} catch (err) {
			setRecipes([]);
			setError(errorText(err));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	const selected = recipes.find((r) => r.id === selectedId) ?? null;

	const handleRun = async () => {
		if (!selected || !sessionId || running) return;
		setRunning(true);
		setResult(null);
		try {
			const inputs = jsonInput(inputsText);
			const outcome = await executeRecipe(selected.id, inputs, sessionId);
			if (outcome.stepResults.length !== selected.stepCount)
				throw new Error("配方步骤数量已变更，请刷新列表");
			setResult(outcome);
		} catch (err) {
			setResult({ error: errorText(err) });
		} finally {
			setRunning(false);
			void useToolsStore.getState().refreshExecutions();
		}
	};

	const failed =
		result && ("error" in result || result.stepResults.some((step) => step.status === "error"));

	return (
		<div className="tools-workspace">
			<aside className="tools-catalog">
				<div className="flex items-center justify-between gap-2 border-b px-4 py-3">
					<div className="flex min-w-0 flex-col gap-0.5">
						<h2 className="text-sm font-semibold tracking-tight">配方</h2>
						<p className="text-2xs tabular-nums text-muted-foreground">{recipes.length} 个配方</p>
					</div>
					<Button
						type="button"
						size="sm"
						variant="ghost"
						disabled={loading || running}
						icon={<RefreshCw size={14} strokeWidth={1.5} aria-hidden="true" />}
						onClick={() => void refresh()}
					>
						刷新
					</Button>
				</div>
				<div className="flex-1 overflow-y-auto">
					{loading && recipes.length === 0 ? (
						<SkeletonList rows={4} />
					) : recipes.length === 0 ? (
						<p className="p-4 text-center text-xs text-muted-foreground">
							{error !== null ? "无法读取配方" : "未找到配方"}
						</p>
					) : (
						<ul className="flex flex-col gap-0.5 p-2">
							{recipes.map((recipe) => {
								const active = selectedId === recipe.id;
								return (
									<li key={recipe.id}>
										<button
											type="button"
											disabled={running}
											aria-current={active ? "true" : undefined}
											onClick={() => {
												if (recipe.id !== selectedId) setInputsText("{}");
												setSelectedId(recipe.id);
												setResult(null);
											}}
											className="tools-option disabled:opacity-50"
										>
											<span className="truncate text-sm font-medium">{recipe.name}</span>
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
				{!selected && loading ? (
					<SkeletonList rows={3} />
				) : error !== null ? (
					<div
						role="alert"
						className="flex flex-1 flex-col items-center justify-center gap-3 p-5 text-xs"
					>
						<p>无法读取配方，请检查配方文件后刷新。</p>
						<TechnicalDetails label="错误详情" value={error} />
						<Button onClick={() => void refresh()}>重新读取</Button>
					</div>
				) : !selected ? (
					<EmptyState
						icon={<ClipboardList size={20} strokeWidth={1.5} aria-hidden="true" />}
						title={recipes.length ? "选择一个配方" : "还没有配方"}
						description={
							recipes.length
								? "配方会按预设步骤运行多个工具。选择配方后，检查输入并在打开的对话中确认操作。"
								: "配方是一组预先保存的工具操作。添加配方文件后点「刷新」，也可以在「更多功能」中选择「连接多个工具」。"
						}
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
									variant="primary"
									icon={<Play size={14} strokeWidth={1.5} aria-hidden="true" />}
									onClick={() => void handleRun()}
									disabled={running || loading || !sessionId || selected.stepCount === 0}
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
						{(!sessionId || running || selected.stepCount === 0) && (
							<p role="status" className="text-xs text-muted-foreground">
								{running
									? "如需确认，请回到发起操作的对话处理。"
									: !sessionId
										? "请先打开一段对话。配方会使用它的工作目录，并在对话里请求确认。"
										: "配方没有可运行的步骤。"}
							</p>
						)}
						<div className="space-y-2 text-xs">
							<p>没有额外输入时可以直接运行。需要传入数据时，展开下方编辑器填写。</p>
							<details>
								<summary>高级输入 {inputsText.trim() !== "{}" && "（已修改）"}</summary>
								<div className="mt-2 rounded-lg border bg-muted">
									<textarea
										aria-label="输入参数 JSON"
										disabled={running}
										className="block min-h-24 w-full resize-y bg-transparent p-3 font-mono text-xs leading-relaxed focus:outline-none"
										value={inputsText}
										onChange={(e) => setInputsText(e.target.value)}
										spellCheck={false}
									/>
								</div>
							</details>
						</div>
						{running && <SlowNotice label="配方还在运行，请检查对话中是否有待确认的操作。" />}
						{result !== null && (
							<Section
								title="执行结果"
								icon={<Play size={14} strokeWidth={1.5} aria-hidden="true" />}
								actions={
									<Badge tone={failed ? "danger" : "primary"}>{failed ? "失败" : "完成"}</Badge>
								}
							>
								{"error" in result ? (
									<div role="alert" className="text-xs">
										<p>运行失败，请核对输入内容和当前对话。</p>
										<TechnicalDetails label="错误详情" value={result.error} />
									</div>
								) : (
									<ol>
										{result.stepResults.map((step, index) => (
											<li
												key={step.stepId}
												className="border-b py-2 text-xs [overflow-wrap:anywhere]"
											>
												第 {index + 1} 步　
												{step.status === "success"
													? "已完成"
													: step.status === "skipped"
														? "已跳过"
														: "失败"}
												<TechnicalDetails label="步骤详情" value={step} />
											</li>
										))}
									</ol>
								)}
							</Section>
						)}
					</Page>
				)}
			</div>
		</div>
	);
}
