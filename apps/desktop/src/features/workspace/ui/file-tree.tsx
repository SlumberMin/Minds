import { ChevronDown, ChevronRight, File, FileCode, FileText, Folder } from "lucide-react";
import { useEffect } from "react";
import type { DirEntryDto } from "../../../bridge";
import { useContextMenu } from "../../../components/context-menu";
import { entrySizeLabel, fileKindHint, useTreeStore, visibleRows } from "../model/tree-store";

interface FileTreeProps {
	workspaceId: string;
	/** Called when a file row is chosen. */
	onOpenFile: (path: string) => void;
	selectedPath: string | null;
	/** Git's word for each changed path, so a row says what happened to it. */
	changeLabels?: ReadonlyMap<string, string>;
}

function EntryIcon({ entry }: { entry: DirEntryDto }) {
	if (entry.kind === "directory") return <Folder size={14} strokeWidth={1.5} />;
	if (entry.kind === "symlink") return <File size={14} strokeWidth={1.5} />;
	switch (fileKindHint(entry.name)) {
		case "code":
			return <FileCode size={14} strokeWidth={1.5} />;
		case "text":
		case "config":
			return <FileText size={14} strokeWidth={1.5} />;
		default:
			return <File size={14} strokeWidth={1.5} />;
	}
}

/**
 * Lazy file tree: a directory is read the first time it is expanded.
 *
 * Loading everything up front would be wrong for a large checkout, and the
 * domain layer caps a single listing at 5000 entries, so lazy expansion is the
 * only sane shape.
 */
export function FileTree({ workspaceId, onOpenFile, selectedPath, changeLabels }: FileTreeProps) {
	const listings = useTreeStore((state) => state.listings);
	const expanded = useTreeStore((state) => state.expanded);
	const loading = useTreeStore((state) => state.loading);
	const error = useTreeStore((state) => state.error);
	const load = useTreeStore((state) => state.load);
	const toggle = useTreeStore((state) => state.toggle);
	const reset = useTreeStore((state) => state.reset);
	const menu = useContextMenu();

	// A different workspace starts from a clean tree.
	useEffect(() => {
		reset();
		void load(workspaceId, "");
	}, [workspaceId, load, reset]);

	const rows = visibleRows({ listings, expanded, loading, error });
	const rootLoaded = listings[""] !== undefined;

	if (error) {
		return (
			<div className="px-3 py-2">
				<p role="alert" className="text-2xs text-destructive">
					读取目录失败：{error}
				</p>
				<button
					type="button"
					className="mt-1.5 rounded-md border border-border px-2 py-1 text-2xs hover:bg-accent"
					onClick={() => void load(workspaceId, "")}
				>
					重试
				</button>
			</div>
		);
	}

	if (!rootLoaded) {
		return (
			<div className="px-3 py-2" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取目录…</span>
			</div>
		);
	}

	if (rows.length === 0) {
		return (
			<div className="px-3 py-2">
				<p className="text-2xs text-muted-foreground">这个目录是空的。</p>
			</div>
		);
	}

	return (
		<ul aria-label="文件树" className="py-1">
			{menu.element}
			{rows.map(({ entry, depth }) => {
				const isExpanded = expanded.has(entry.path);
				const isDirectory = entry.kind === "directory";
				const size = entrySizeLabel(entry);
				const change = changeLabels?.get(entry.path);
				return (
					<li key={entry.path}>
						<button
							type="button"
							aria-expanded={isDirectory ? isExpanded : undefined}
							aria-current={selectedPath === entry.path ? "true" : undefined}
							title={size ? `${entry.path} ${size}` : entry.path}
							className={`relative flex h-6 w-full min-w-0 items-center gap-1.5 pr-2 text-left text-xs transition-colors duration-(--motion-fast) focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none ${
								selectedPath === entry.path
									? "bg-tint-soft text-foreground"
									: "text-sidebar-foreground hover:bg-sidebar-accent"
							}`}
							style={{
								paddingLeft: `${8 + depth * 12}px`,
							}}
							onClick={() => {
								if (isDirectory) void toggle(workspaceId, entry.path);
								else onOpenFile(entry.path);
							}}
							onContextMenu={(event) =>
								menu.openAt(event, [
									isDirectory
										? {
												label: isExpanded ? "折叠" : "展开",
												run: () => void toggle(workspaceId, entry.path),
											}
										: { label: "打开", run: () => onOpenFile(entry.path) },
									{
										label: "复制相对路径",
										run: () => void navigator.clipboard?.writeText(entry.path),
									},
								])
							}
						>
							{depth > 0 && (
								<span
									aria-hidden="true"
									className="pointer-events-none absolute inset-y-0 left-[14px]"
									style={{
										width: `${depth * 12}px`,
										backgroundImage:
											"linear-gradient(to right, var(--sidebar-border) 1px, transparent 1px)",
										backgroundSize: "12px 100%",
									}}
								/>
							)}
							{isDirectory ? (
								isExpanded ? (
									<ChevronDown size={12} strokeWidth={2} className="shrink-0" />
								) : (
									<ChevronRight size={12} strokeWidth={2} className="shrink-0" />
								)
							) : (
								<span className="w-3 shrink-0" />
							)}
							<span className="shrink-0 text-muted-foreground">
								<EntryIcon entry={entry} />
							</span>
							<span className="truncate">{entry.name}</span>
							{change && (
								<span className="ml-auto shrink-0 pl-1 text-2xs text-muted-foreground">
									{change}
								</span>
							)}
							{loading.has(entry.path) && (
								<span className="ml-auto text-2xs text-muted-foreground">…</span>
							)}
						</button>
					</li>
				);
			})}
		</ul>
	);
}
