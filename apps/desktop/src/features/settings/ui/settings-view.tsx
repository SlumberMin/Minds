import { useEffect, useMemo, useState } from "react";
import {
	isTauriHost,
	type ModelEntry,
	modelsSnapshot,
	type SettingEntry,
	settingsSnapshot,
} from "../../../bridge";
import { coverage, isRecommended } from "../model/curated";
import { useSettingsFocusStore } from "../model/settings-focus";
import { groupSettings } from "../model/settings-model";
import {
	readLastGroup,
	SETTINGS_GROUPS,
	type SettingsGroupId,
	searchGroups,
	settingsOf,
	writeLastGroup,
} from "../model/settings-nav";
import { GroupContent } from "./group-content";
import { SettingsList } from "./settings-list";

type Phase =
	| { state: "loading" }
	| { state: "ready"; settings: SettingEntry[]; models: ModelEntry[] }
	| { state: "failed"; message: string };

/** A navigation group, or the advanced entry that lists every runtime key. */
type Selection = SettingsGroupId | "all";

/**
 * The settings surface: eight groups on the left, one group's content on the
 * right.
 *
 * Everything shown comes from the runtime's own schema (`omp config list`), and
 * everything written goes back through `omp config set`. There is no local copy
 * of the settings file anywhere in this app: the runtime owns its layered
 * config, including fields a newer version may add.
 */
export function SettingsView() {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });
	const [query, setQuery] = useState("");
	const [selection, setSelection] = useState<Selection>(() => readLastGroup());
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

	const choose = (next: Selection) => {
		setSelection(next);
		// The advanced list is not a place to come back to; only a group is.
		if (next !== "all") writeLastGroup(next);
	};

	// A command asked for a specific group; take it once and forget it, so
	// reopening settings later lands where the user last was rather than where
	// a command happened to point.
	const requested = useSettingsFocusStore((state) => state.requested);
	const clearRequested = useSettingsFocusStore((state) => state.clear);
	useEffect(() => {
		if (!requested) return;
		setSelection(requested);
		setQuery("");
		writeLastGroup(requested);
		clearRequested();
	}, [requested, clearRequested]);

	const searching = query.trim().length > 0;
	const hits = useMemo(
		() => (phase.state === "ready" ? searchGroups(phase.settings, query) : []),
		[phase, query],
	);
	// The runtime exposes ~688 keys, most of them terminal-rendering internals.
	// A group shows the curated handful; "全部设置" is the opt-in.
	const curated = useMemo(
		() =>
			phase.state === "ready" ? phase.settings.filter((entry) => isRecommended(entry.key)) : [],
		[phase],
	);
	const everything = useMemo(
		() => (phase.state === "ready" ? groupSettings(phase.settings) : []),
		[phase],
	);

	const onChanged = (next: SettingEntry) => {
		setPhase((current) =>
			current.state === "ready"
				? {
						...current,
						settings: current.settings.map((item) => (item.key === next.key ? next : item)),
					}
				: current,
		);
	};

	if (phase.state === "loading") {
		return (
			<div className="flex flex-1 flex-col gap-2 px-4 py-4" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取 AI 引擎设置…</span>
				{[0, 1, 2].map((row) => (
					<span key={row} className="minds-skeleton h-8 w-full rounded-md" />
				))}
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

	const activeGroup = selection === "all" ? null : SETTINGS_GROUPS.find((g) => g.id === selection);
	const approvalConfig =
		phase.settings.find((entry) => entry.key === "tools.approvalMode")?.value ?? null;

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-11 shrink-0 items-center gap-3 border-b border-border px-4">
				<h1 className="text-sm font-medium tracking-tight">设置</h1>
				<input
					type="search"
					aria-label="搜索设置项"
					value={query}
					placeholder="搜索设置项…"
					className="h-7 w-64 rounded-md border border-border bg-transparent px-2 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
					onChange={(event) => setQuery(event.target.value)}
				/>
				<span className="ml-auto text-2xs text-muted-foreground">
					{phase.models.length} 个模型 · {coverage(phase.settings.length)}
				</span>
			</div>

			{error && (
				<p role="alert" className="border-b border-destructive/40 px-4 py-1.5 text-2xs">
					{error}
				</p>
			)}

			<div className="flex min-h-0 flex-1">
				<nav
					aria-label="设置分组"
					className="w-52 shrink-0 overflow-y-auto border-r border-border px-2 py-3"
				>
					<ul className="space-y-0.5">
						{SETTINGS_GROUPS.map((group) => (
							<li key={group.id}>
								<button
									type="button"
									aria-current={!searching && selection === group.id ? "true" : undefined}
									className={navClass(!searching && selection === group.id)}
									onClick={() => choose(group.id)}
								>
									{group.label}
								</button>
							</li>
						))}
					</ul>
					<p className="mt-3 px-2 text-2xs text-muted-foreground">高级</p>
					<button
						type="button"
						aria-current={!searching && selection === "all" ? "true" : undefined}
						className={navClass(!searching && selection === "all")}
						onClick={() => choose("all")}
					>
						全部设置
					</button>
				</nav>

				<div className="min-h-0 flex-1 overflow-y-auto">
					{searching ? (
						<>
							{hits.map((hit) => (
								<SettingsList
									key={hit.group?.id ?? "unplaced"}
									title={hit.group?.label ?? "其他设置项"}
									entries={hit.entries}
									onChanged={onChanged}
									onError={setError}
								/>
							))}
							{hits.length === 0 && (
								<p className="px-4 py-8 text-center text-2xs text-muted-foreground">
									没有匹配的设置项。
								</p>
							)}
						</>
					) : activeGroup ? (
						<section aria-label={activeGroup.label}>
							<p className="border-b border-border px-4 py-2 text-2xs text-muted-foreground">
								{activeGroup.summary}
							</p>
							<GroupContent
								group={activeGroup.id}
								entries={settingsOf(curated, activeGroup.id)}
								models={phase.models}
								approvalConfig={approvalConfig}
								onChanged={onChanged}
								onError={setError}
							/>
						</section>
					) : (
						<>
							<p className="border-b border-border px-4 py-2 text-2xs text-muted-foreground">
								AI 引擎暴露的全部配置项，包括终端渲染与内部调优；改动会写回 AI 引擎自己的配置。
							</p>
							{everything.map((group) => (
								<SettingsList
									key={group.label}
									title={group.label}
									entries={group.entries}
									onChanged={onChanged}
									onError={setError}
								/>
							))}
							{everything.length === 0 && (
								<p className="px-4 py-8 text-center text-2xs text-muted-foreground">
									没有可显示的设置项。
								</p>
							)}
						</>
					)}
				</div>
			</div>
		</div>
	);
}

function navClass(selected: boolean): string {
	return `w-full rounded-md px-2 py-1 text-left text-2xs transition-colors ${
		selected
			? "bg-secondary text-secondary-foreground"
			: "text-muted-foreground hover:bg-accent/50 hover:text-foreground"
	}`;
}
