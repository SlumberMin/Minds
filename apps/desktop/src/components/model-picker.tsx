import type { SessionModel, ThinkingLevel } from "@minds/runtime-contract";
import { cn } from "@minds/ui";
import { useEffect, useRef, useState } from "react";
import { isTauriHost, type ModelEntry, setThinkingLevel, switchModel } from "../bridge";
import { useConversationStore } from "../features/conversation/model/conversation-store";
import { useModelsStore } from "../features/conversation/model/models-store";
import { ModelBadge } from "./model-badge";
import { filterModels, groupModels, isCurrent, THINKING_LABELS } from "./model-picker-model";

/**
 * Header model picker. Switching is scoped to the open session, so the model
 * changes for the transcript the user is reading — not as a global default.
 * The runtime confirms the change with `model_changed`, which updates the
 * badge from the conversation store; we do not optimistically edit it here.
 */
interface PickerProps {
	sessionId: string | null;
	model: SessionModel | null;
	disabled?: boolean;
	disabledReason?: string | null;
}

export function ModelPicker(props: PickerProps) {
	const { sessionId, model } = props;
	return (
		<SessionPicker key={JSON.stringify([sessionId, model?.provider, model?.modelId])} {...props} />
	);
}

function SessionPicker({ sessionId, model, disabled, disabledReason }: PickerProps) {
	const [pending, setPending] = useState<ThinkingLevel | null>(null);
	const [confirmation, setConfirmation] = useState<{
		requested: ThinkingLevel;
		actual: ThinkingLevel;
		source: SessionModel | null;
	} | null>(null);
	const current =
		confirmation && confirmation.source === model ? confirmation.actual : model?.thinkingLevel;
	const feedback =
		confirmation && confirmation.actual === current
			? confirmation.requested === current
				? `已切换为${THINKING_LABELS[current]}`
				: `未切换到${THINKING_LABELS[confirmation.requested]}，引擎当前为${THINKING_LABELS[current]}`
			: null;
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

	// The reply can precede the session event. A newer model snapshot takes precedence.
	const chooseLevel = async (level: ThinkingLevel) => {
		if (!sessionId || !isTauriHost) return;
		setBusy(true);
		setError(null);
		try {
			const owner = useConversationStore.getState().retry;
			setPending(level);
			const actual = await setThinkingLevel(sessionId, level);
			setConfirmation({ requested: level, actual, source: model });
			// Reconnecting immediately after the acknowledgement must use the
			// confirmed selector, even if the event batch is still in flight.
			const live = useConversationStore.getState();
			if (model && live.model === model && live.sessionId === sessionId && live.retry === owner) {
				live.confirmModel({ ...model, thinkingLevel: actual });
			}
		} catch (failure) {
			setError(`思考深度切换失败：${failure instanceof Error ? failure.message : String(failure)}`);
		} finally {
			setPending(null);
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
				{current && (
					<span className="workbench-effort ml-1 shrink-0 text-2xs">
						思考·{THINKING_LABELS[current]}
					</span>
				)}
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
								<p className="px-1 py-0.5 text-2xs text-muted-foreground">
									思考深度 · {current ? `当前：${THINKING_LABELS[current]}` : "当前未知"}
								</p>
								<p role="status" className="px-1 text-2xs text-muted-foreground">
									{pending ? `正在切换到${THINKING_LABELS[pending]}…` : !error && feedback}
								</p>
								<div className="flex flex-wrap gap-1 px-1">
									{model.thinkingLevels.map((level) => (
										<button
											key={level}
											type="button"
											aria-pressed={current === level}
											disabled={busy || !sessionId || !isTauriHost || (current === level && !error)}
											className={cn(
												"minds-menu-item rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40 aria-pressed:disabled:opacity-100",
												current === level && "border-ring bg-accent font-semibold",
											)}
											onClick={() => void chooseLevel(level)}
										>
											{current === level && "✓ "}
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
