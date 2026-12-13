import { Button, cn } from "@minds/ui";
import {
	Activity,
	BookOpen,
	Bot,
	Cpu,
	type LucideIcon,
	Palette,
	Plug,
	Search,
	ShieldCheck,
	SlidersHorizontal,
} from "lucide-react";
import { domAnimation, LazyMotion, useReducedMotion } from "motion/react";
import * as m from "motion/react-m";
import { useEffect, useMemo, useRef, useState } from "react";
import type { SettingEntry } from "../../../bridge";
import { isRecommended } from "../model/curated";
import { useSettingsData } from "../model/settings-data";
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

type Selection = SettingsGroupId | "all";

const ICONS: Record<Selection, LucideIcon> = {
	general: SlidersHorizontal,
	appearance: Palette,
	models: Cpu,
	extensions: Plug,
	skills: BookOpen,
	assistants: Bot,
	permissions: ShieldCheck,
	diagnostics: Activity,
	all: SlidersHorizontal,
};
const NAVIGATION = [
	{ label: "应用", ids: ["general", "appearance"] },
	{ label: "工作方式", ids: ["models", "permissions", "extensions", "skills", "assistants"] },
	{ label: "支持", ids: ["diagnostics", "all"] },
] as const satisfies ReadonlyArray<{ label: string; ids: readonly Selection[] }>;

function groupOf(id: Selection) {
	return SETTINGS_GROUPS.find((group) => group.id === id);
}

export function SettingsView({ onOpenConversation }: { onOpenConversation: () => void }) {
	const [selection, setSelection] = useState<Selection>(() => readLastGroup());
	const [query, setQuery] = useState("");
	const [error, setError] = useState<string | null>(null);
	const scroll = useRef<HTMLDivElement>(null);
	const requested = useSettingsFocusStore((state) => state.requested);
	const clearRequested = useSettingsFocusStore((state) => state.clear);
	const reduceMotion = useReducedMotion();
	const { settings, models, onChanged } = useSettingsData(selection === "models");
	const active = groupOf(selection);
	const term = query.trim();
	const searching = term.length > 0;
	const heading = searching ? "搜索结果" : (active?.label ?? "全部设置");
	const results = settings.result;
	const panels = useMemo(
		() => (results.status === "ready" ? searchGroups(results.data, term) : []),
		[results, term],
	);
	const sections = useMemo(
		() => (results.status === "ready" ? groupSettings(results.data) : []),
		[results],
	);
	const shortcuts = searching
		? SETTINGS_GROUPS.filter((group) =>
				[group.label, group.summary].some((part) => part.includes(term)),
			)
		: [];
	const curated =
		results.status === "ready" && active
			? settingsOf(
					results.data.filter((entry) => isRecommended(entry.key)),
					active.id,
				)
			: [];
	const approval =
		results.status === "ready"
			? (results.data.find((entry) => entry.key === "tools.approvalMode")?.value ?? null)
			: null;

	function choose(next: Selection) {
		setSelection(next);
		setQuery("");
		setError(null);
		if (next !== "all") writeLastGroup(next);
		scroll.current?.scrollTo({ top: 0 });
	}

	useEffect(() => {
		if (!requested) return;
		setSelection(requested);
		setQuery("");
		writeLastGroup(requested);
		clearRequested();
		scroll.current?.scrollTo({ top: 0 });
	}, [requested, clearRequested]);

	const list = (title: string, entries: SettingEntry[], id: string) => (
		<SettingsList
			key={id}
			advanced
			title={title}
			entries={entries}
			onChanged={onChanged}
			onError={setError}
		/>
	);

	return (
		<div className="settings-layout min-h-0 min-w-0 flex-1">
			<nav className="settings-navigation" aria-label="设置分组">
				<label className="settings-search">
					<Search size={16} aria-hidden="true" />
					<span className="sr-only">搜索设置</span>
					<input
						type="search"
						placeholder="搜索设置…"
						value={query}
						onChange={(event) => {
							setQuery(event.target.value);
							scroll.current?.scrollTo({ top: 0 });
						}}
					/>
				</label>
				{NAVIGATION.map(({ label, ids }) => (
					<div key={label} className="mb-4">
						<p className="settings-nav-heading">{label}</p>
						<ul className="space-y-0.5">
							{ids.map((id) => {
								const Icon = ICONS[id];
								const current = selection === id && !searching;
								const label = groupOf(id)?.label ?? "全部设置";
								return (
									<li key={id}>
										<button
											type="button"
											aria-current={current ? "page" : undefined}
											aria-label={label}
											title={label}
											className={cn("settings-nav-item", current && "is-current")}
											onClick={() => choose(id)}
										>
											<Icon size={17} strokeWidth={1.65} aria-hidden="true" />
											<span>{label}</span>
										</button>
									</li>
								);
							})}
						</ul>
					</div>
				))}
			</nav>

			<div ref={scroll} className="settings-scroll">
				<div className="settings-content">
					<header className="settings-page-heading">
						<h1>{heading}</h1>
						{!searching && (
							<p>{active?.summary ?? "查看 AI 引擎公开的完整配置。修改将写回原有配置。"}</p>
						)}
					</header>
					{error && (
						<p className="settings-callout" role="alert">
							{error}
						</p>
					)}
					<LazyMotion features={domAnimation}>
						<m.div
							key={searching ? "search" : selection}
							initial={reduceMotion ? false : { opacity: 0 }}
							animate={{ opacity: 1 }}
							transition={{ duration: reduceMotion ? 0 : sectionDuration() }}
							className="settings-stack"
						>
							{searching ? (
								<>
									{shortcuts.length > 0 && (
										<section className="flex flex-wrap gap-2" aria-label="设置分组匹配">
											{shortcuts.map((group) => (
												<Button key={group.id} size="lg" onClick={() => choose(group.id)}>
													{group.label}
												</Button>
											))}
										</section>
									)}
									{panels.map((hit) =>
										list(hit.group?.label ?? "其他设置项", hit.entries, hit.group?.id ?? "other"),
									)}
									{results.status === "ready" && panels.length === 0 && shortcuts.length === 0 && (
										<p className="settings-callout" role="status">
											没有匹配的设置。可以试试更短的关键词。
										</p>
									)}
								</>
							) : active ? (
								<GroupContent
									group={active.id}
									entries={curated}
									models={models.result}
									retryModels={models.retry}
									approvalConfig={approval}
									onChanged={onChanged}
									onError={setError}
									onOpenConversation={onOpenConversation}
								/>
							) : (
								<>
									{sections.map((group) => list(group.label, group.entries, group.label))}
									{results.status === "ready" && sections.length === 0 && (
										<p className="settings-callout">没有可显示的引擎设置。</p>
									)}
								</>
							)}
							{(searching || selection === "all") && results.status === "loading" && (
								<p className="settings-callout" role="status">
									正在读取引擎设置…
								</p>
							)}
							{results.status === "error" && (
								<div className="settings-callout flex items-center gap-3" role="alert">
									<div className="min-w-0 flex-1">
										<p className="font-medium text-foreground">引擎设置暂不可用</p>
										<p className="mt-1 break-words">{results.message}</p>
									</div>
									<Button size="lg" onClick={settings.retry}>
										重试
									</Button>
								</div>
							)}
						</m.div>
					</LazyMotion>
				</div>
			</div>
		</div>
	);
}

function sectionDuration(): number {
	const value = getComputedStyle(document.documentElement).getPropertyValue("--motion-fast").trim();
	const amount = Number.parseFloat(value);
	if (!Number.isFinite(amount)) return 0;
	return value.endsWith("ms") ? amount / 1000 : amount;
}
