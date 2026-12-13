import type { SessionModel, ThinkingLevel } from "@minds/runtime-contract";
import { cn } from "@minds/ui";
import { useEffect, useRef, useState } from "react";
import { isTauriHost, type ModelEntry, setThinkingLevel, switchModel } from "../bridge";
import { useModelsStore } from "../features/conversation/model/models-store";
import { ModelBadge } from "./model-badge";
import { filterModels, groupModels, isCurrent, THINKING_LABELS } from "./model-picker-model";

/**
 * Header model picker. Switching is scoped to the open session, so the model
 * changes for the transcript the user is reading — not as a global default.
 * The runtime confirms the change with `model_changed`, which updates the
 * badge from the conversation store; we do not optimistically edit it here.
 */
export function ModelPicker({
	sessionId,
	model,
	disabled = false,
	disabledReason = null,
}: {
	sessionId: string | null;
	model: SessionModel | null;
	/** The engine reported it cannot switch models; the badge stays, the menu goes. */
	disabled?: boolean;
	disabledReason?: string | null;
}) {
	const [open, setOpen] = useState(false);
	const models = useModelsStore((state) => state.models);
	const loaded = useModelsStore((state) => state.loaded);
	const loadError = useModelsStore((state) => state.error);
	const loadModels = useModelsStore((state) => state.load);
	const [query, setQuery] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const searchRef = useRef<HTMLInputElement>(null);

	useEffect(() => {
		if (open) void loadModels();
	}, [open, loadModels]);

	useEffect(() => {
		if (!open) return;
		searchRef.current?.focus();
		const onKey = (event: KeyboardEvent) => {
			if (event.key === "Escape") setOpen(false);
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [open]);

	const select = async (entry: ModelEntry) => {
		if (!sessionId || !isTauriHost) return;
		setBusy(true);
		setError(null);
		try {
			await switchModel(sessionId, entry.provider, entry.id);
			setOpen(false);
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	const groups = groupModels(filterModels(models, query));

	/**
	 * Thinking effort goes to the same session, but the runtime answers with the
	 * level the active model actually accepts — so the store, not this menu, is
	 * what the user ends up seeing.
	 */
	const chooseLevel = async (level: ThinkingLevel) => {
		if (!sessionId || !isTauriHost) return;
		setBusy(true);
		setError(null);
		try {
			await setThinkingLevel(sessionId, level);
			setOpen(false);
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	if (disabled) {
		return (
			<span className="workbench-model" title={disabledReason ?? undefined}>
				<ModelBadge model={model} />
			</span>
		);
	}

	return (
		<div className="workbench-model relative">
			<button
				type="button"
				aria-expanded={open}
				title={sessionId ? "切换当前会话的模型" : "先打开一个会话"}
				className="minds-pressable flex w-full min-w-0 items-center rounded-md hover:bg-accent/60"
				onClick={() => setOpen((value) => !value)}
			>
				<ModelBadge model={model} />
				<span aria-hidden="true" className="ml-0.5 shrink-0 text-2xs text-muted-foreground">
					▾
				</span>
			</button>
			{open && (
				<>
					<div className="fixed inset-0 z-40" aria-hidden="true" onClick={() => setOpen(false)} />
					<div
						role="dialog"
						aria-modal="true"
						aria-label="选择模型"
						className="minds-popover-in glass-modal absolute top-full right-0 z-50 mt-1 w-80 rounded-xl border border-border p-2"
					>
						<input
							ref={searchRef}
							type="search"
							aria-label="搜索模型"
							placeholder="搜索模型…"
							value={query}
							onChange={(event) => setQuery(event.target.value)}
							className="mb-2 w-full rounded-md border border-border bg-background px-2 py-1 text-2xs outline-none focus:border-ring"
						/>
						{!isTauriHost && (
							<p className="px-1 py-2 text-2xs text-muted-foreground">
								浏览器预览不切换本机的模型。
							</p>
						)}
						{isTauriHost && !loaded && (
							<p className="px-1 py-2 text-2xs text-muted-foreground">正在读取模型…</p>
						)}
						{(error ?? loadError) && (
							<p role="alert" className="px-1 py-2 text-2xs text-foreground">
								{error ?? loadError}
							</p>
						)}
						{isTauriHost && loaded && groups.length === 0 && (
							<p className="px-1 py-2 text-2xs text-muted-foreground">没有匹配的模型。</p>
						)}
						<div className="max-h-72 overflow-y-auto">
							{groups.map((group) => (
								<div key={group.provider} className="mb-1">
									<p className="px-1 py-0.5 font-mono text-2xs text-muted-foreground">
										{group.provider}
									</p>
									{group.models.map((entry) => (
										<button
											key={entry.selector}
											type="button"
											disabled={busy || !sessionId || !isTauriHost}
											className="minds-menu-item flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-2xs hover:bg-accent disabled:opacity-40"
											onClick={() => void select(entry)}
										>
											<span className="min-w-0 flex-1 truncate">{entry.name || entry.id}</span>
											{isCurrent(model, entry) && (
												<span className="shrink-0 text-muted-foreground">当前</span>
											)}
										</button>
									))}
								</div>
							))}
						</div>
						{model && model.thinkingLevels.length > 0 && (
							<div className="mt-2 border-t border-border pt-2">
								<p className="px-1 py-0.5 text-2xs text-muted-foreground">思考深度</p>
								<div className="flex flex-wrap gap-1 px-1">
									{model.thinkingLevels.map((level) => (
										<button
											key={level}
											type="button"
											aria-pressed={model.thinkingLevel === level}
											disabled={busy || !sessionId || !isTauriHost}
											className={cn(
												"minds-menu-item rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40",
												model.thinkingLevel === level && "bg-accent",
											)}
											onClick={() => void chooseLevel(level)}
										>
											{THINKING_LABELS[level]}
										</button>
									))}
								</div>
							</div>
						)}
					</div>
				</>
			)}
		</div>
	);
}
