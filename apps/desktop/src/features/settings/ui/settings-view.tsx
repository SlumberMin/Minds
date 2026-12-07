import { useEffect, useMemo, useState } from "react";
import {
	isTauriHost,
	type ModelEntry,
	modelsSnapshot,
	type SettingEntry,
	setSetting,
	settingsSnapshot,
} from "../../../bridge";
import { savedApprovalMode } from "../../setup/model/wizard-store";
import { configAgrees, describeApproval, warningFor } from "../model/approval-model";
import { coverage, hintFor, isRecommended, labelFor } from "../model/curated";
import {
	displayValue,
	editorFor,
	filterSettings,
	formatTokens,
	groupSettings,
	modelsByProvider,
} from "../model/settings-model";
import { DiagnosticsSection } from "./diagnostics-section";
import { McpSection } from "./mcp-section";

type Phase =
	| { state: "loading" }
	| { state: "ready"; settings: SettingEntry[]; models: ModelEntry[] }
	| { state: "failed"; message: string };

/**
 * The settings surface.
 *
 * Everything shown comes from the runtime's own schema (`omp config list`), and
 * everything written goes back through `omp config set`. There is no local copy
 * of the settings file anywhere in this app: the runtime owns its layered
 * config, including fields a newer version may add.
 */
export function SettingsView() {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });
	const [query, setQuery] = useState("");
	// The runtime exposes ~688 keys, most of them terminal-rendering internals.
	// The default view is the curated handful; "全部" is opt-in.
	const [showAll, setShowAll] = useState(false);
	const [error, setError] = useState<string | null>(null);

	useEffect(() => {
		let cancelled = false;
		void (async () => {
			// The browser preview has no shell to ask.
			if (!isTauriHost) {
				if (!cancelled) setPhase({ state: "ready", settings: [], models: [] });
				return;
			}
			try {
				const [settings, models] = await Promise.all([settingsSnapshot(), modelsSnapshot()]);
				if (!cancelled) setPhase({ state: "ready", settings, models });
			} catch (failure) {
				if (!cancelled) {
					setPhase({
						state: "failed",
						message: failure instanceof Error ? failure.message : String(failure),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, []);

	const groups = useMemo(() => {
		if (phase.state !== "ready") return [];
		const visible = showAll
			? phase.settings
			: phase.settings.filter((entry) => isRecommended(entry.key));
		return groupSettings(filterSettings(visible, query));
	}, [phase, query, showAll]);

	if (phase.state === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取 Runtime 设置…</span>
			</div>
		);
	}

	if (phase.state === "failed") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1.5 px-6 text-center">
				<p role="alert" className="text-sm">
					无法读取设置。
				</p>
				<p className="max-w-md text-2xs leading-relaxed text-muted-foreground">{phase.message}</p>
			</div>
		);
	}

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-11 shrink-0 items-center gap-3 border-b border-border px-4">
				<h1 className="text-sm font-medium tracking-tight">设置</h1>
				<input
					type="search"
					value={query}
					placeholder="搜索设置项…"
					className="h-7 w-64 rounded-md border border-border bg-transparent px-2 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
					onChange={(event) => setQuery(event.target.value)}
				/>
				<button
					type="button"
					aria-pressed={showAll}
					className={
						showAll
							? "rounded-md bg-accent px-2 py-0.5 text-2xs"
							: "rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent"
					}
					onClick={() => setShowAll((current) => !current)}
				>
					{showAll ? "只看常用" : "显示全部"}
				</button>
				<span className="ml-auto text-2xs text-muted-foreground">
					{phase.models.length} 个模型 · {coverage(phase.settings.length)}
				</span>
			</div>

			{error && (
				<p role="alert" className="border-b border-destructive/40 px-4 py-1.5 text-2xs">
					{error}
				</p>
			)}

			<div className="min-h-0 flex-1 overflow-y-auto">
				<ApprovalPanel
					runtimeConfig={
						phase.settings.find((entry) => entry.key === "tools.approvalMode")?.value ?? null
					}
				/>

				<section className="border-b border-border px-4 py-4">
					<h2 className="mb-2 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
						模型
					</h2>
					<ModelList models={phase.models} />
				</section>

				<McpSection />

				{groups.map((group) => (
					<section key={group.label} className="border-b border-border px-4 py-4">
						<h2 className="mb-1.5 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
							{group.label} · {group.entries.length}
						</h2>
						<ul className="divide-y divide-border/60">
							{group.entries.map((entry) => (
								<SettingRow
									key={entry.key}
									entry={entry}
									onError={setError}
									onChanged={(next) => {
										if (phase.state !== "ready") return;
										setPhase({
											state: "ready",
											settings: phase.settings.map((item) => (item.key === next.key ? next : item)),
											models: phase.models,
										});
									}}
								/>
							))}
						</ul>
					</section>
				))}

				{groups.length === 0 && (
					<p className="px-4 py-8 text-center text-2xs text-muted-foreground">没有匹配的设置项。</p>
				)}

				<DiagnosticsSection />
			</div>
		</div>
	);
}

function ModelList({ models }: { models: ModelEntry[] }) {
	if (models.length === 0) {
		return <p className="text-2xs text-muted-foreground">没有可用的模型。</p>;
	}
	return (
		<div className="space-y-3">
			{modelsByProvider(models).map((group) => (
				<div key={group.provider}>
					<p className="mb-1 font-mono text-2xs text-muted-foreground">{group.provider}</p>
					<ul className="space-y-0.5">
						{group.models.map((model) => (
							<li
								key={model.selector}
								className="flex items-center gap-3 rounded-md px-2 py-1 text-2xs hover:bg-accent/50"
							>
								<span className="min-w-0 flex-1 truncate font-mono">{model.name || model.id}</span>
								{model.reasoning && (
									<span className="shrink-0 text-muted-foreground" title="支持推理档位">
										{model.thinking.join("/") || "推理"}
									</span>
								)}
								<span className="w-14 shrink-0 text-right text-muted-foreground">
									{formatTokens(model.contextWindow)}
								</span>
								<span className="w-20 shrink-0 text-right text-muted-foreground">
									{model.input.includes("image") ? "文本+图像" : "文本"}
								</span>
							</li>
						))}
					</ul>
				</div>
			))}
		</div>
	);
}

function SettingRow({
	entry,
	onChanged,
	onError,
}: {
	entry: SettingEntry;
	onChanged: (entry: SettingEntry) => void;
	onError: (message: string | null) => void;
}) {
	const control = editorFor(entry);
	const [editing, setEditing] = useState<string>(() => asText(entry.value));
	const [saving, setSaving] = useState(false);

	const commit = async (value: string): Promise<void> => {
		setSaving(true);
		onError(null);
		try {
			await setSetting(entry.key, value);
			// Only advance after the CLI accepted it, so the row never shows a
			// value the runtime did not take.
			onChanged({ ...entry, value: asValue(entry, value) });
		} catch (failure) {
			onError(failure instanceof Error ? failure.message : String(failure));
			// Put the row back to what the runtime still has.
			setEditing(asText(entry.value));
		} finally {
			setSaving(false);
		}
	};

	return (
		<li className="flex items-center gap-3 py-1.5">
			<div className="min-w-0 flex-1">
				<div className="flex items-baseline gap-2">
					<p className="truncate text-2xs">{labelFor(entry.key) ?? entry.key}</p>
					{/* The raw key stays visible for anything the user might search for
					    in the runtime's own docs. */}
					{labelFor(entry.key) && (
						<span className="truncate font-mono text-2xs text-muted-foreground">{entry.key}</span>
					)}
					{entry.source === "user" && (
						<span
							className="shrink-0 text-2xs text-muted-foreground"
							title="你在 config.yml 里设置过"
						>
							已改
						</span>
					)}
				</div>
				{(hintFor(entry.key) ?? entry.description) && (
					<p className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-muted-foreground">
						{hintFor(entry.key) ?? entry.description}
					</p>
				)}
			</div>
			<div className="flex w-56 shrink-0 items-center justify-end gap-1.5">
				{control === "boolean" ? (
					<button
						type="button"
						aria-pressed={entry.value === true}
						disabled={saving}
						className={
							entry.value === true
								? "rounded-md bg-primary px-2 py-0.5 text-2xs text-primary-foreground"
								: "rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						}
						onClick={() => void commit(entry.value === true ? "false" : "true")}
					>
						{displayValue(entry)}
					</button>
				) : control === "enum" ? (
					<select
						value={String(entry.value ?? "")}
						disabled={saving}
						className="h-6 max-w-full rounded-md border border-border bg-transparent px-1 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
						onChange={(event) => void commit(event.target.value)}
					>
						{/* A value the runtime has but the recovered choices lack stays
						    selectable rather than being silently dropped. */}
						{!entry.choices?.includes(String(entry.value ?? "")) && entry.value !== null && (
							<option value={String(entry.value)}>{String(entry.value)}</option>
						)}
						{entry.choices?.map((choice) => (
							<option key={choice} value={choice}>
								{choice}
							</option>
						))}
					</select>
				) : control === null ? (
					<span className="truncate text-2xs text-muted-foreground">{displayValue(entry)}</span>
				) : (
					<form
						className="flex items-center gap-1"
						onSubmit={(event) => {
							event.preventDefault();
							void commit(editing);
						}}
					>
						<input
							value={editing}
							disabled={saving}
							className="h-6 w-32 rounded-md border border-border bg-transparent px-1.5 font-mono text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
							onChange={(event) => setEditing(event.target.value)}
						/>
						<button
							type="submit"
							disabled={saving || editing === asText(entry.value)}
							className="rounded-md border border-border px-1.5 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						>
							保存
						</button>
					</form>
				)}
			</div>
		</li>
	);
}

/** A setting value as editable text. */
function asText(value: unknown): string {
	if (value === null || value === undefined) return "";
	if (typeof value === "string") return value;
	if (typeof value === "number" || typeof value === "boolean") return String(value);
	return JSON.stringify(value);
}

/** The value the runtime will hold after a successful write. */
function asValue(entry: SettingEntry, text: string): unknown {
	if (entry.kind === "boolean") return text === "true";
	if (entry.kind === "number") {
		const parsed = Number(text);
		return Number.isFinite(parsed) ? parsed : entry.value;
	}
	return text;
}

/**
 * What the approval mode does, and how it relates to the runtime's own config.
 *
 * The two are separate facts: Minds passes `--approval-mode` per process and
 * never writes `config.yml`, so the config value shown here is *not* what this
 * app uses. Saying that plainly is the point of the panel — otherwise someone
 * who reads `omp config get tools.approvalMode` would draw the wrong
 * conclusion about what will happen when a tool wants to write.
 */
function ApprovalPanel({ runtimeConfig }: { runtimeConfig: unknown }) {
	const mode = savedApprovalMode();
	const described = describeApproval(mode);
	const warning = warningFor(mode);
	const config = typeof runtimeConfig === "string" ? runtimeConfig : null;
	const agrees = configAgrees(mode, config);

	return (
		<section className="border-b border-border px-4 py-4">
			<h2 className="mb-2 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				工具权限
			</h2>
			<div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
				<span className="text-sm">{described.label}</span>
				<span className="font-mono text-2xs text-muted-foreground">
					--approval-mode {described.runtimeMode}
				</span>
			</div>
			<p className="mt-1 max-w-2xl text-2xs leading-relaxed text-muted-foreground">
				{described.summary}
			</p>
			{warning && (
				<p className="mt-1.5 text-2xs text-foreground" role="note">
					{warning}
				</p>
			)}
			<p className="mt-1.5 text-2xs text-muted-foreground">
				{agrees
					? "OMP 自己的配置与这里一致。"
					: `OMP 自己的配置是 ${config ?? "未设置"}，但 Minds 启动时总会显式传入上面的模式，所以生效的是这里的选择。`}
			</p>
			<p className="mt-1 text-2xs text-muted-foreground">
				要修改，重新运行首次设置向导；Minds 不会在后台改动 OMP 的配置。
			</p>
		</section>
	);
}
