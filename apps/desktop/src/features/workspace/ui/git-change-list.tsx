import type { GitFileChange } from "../../../bridge";
import { changeLabel } from "../model/git-change-label";

/** The single letter git prints for a change, as the row's badge. */
export function statusLetter(change: GitFileChange): string {
	if (change.untracked) return "?";
	const letter = change.staged && change.index !== "." ? change.index : change.worktree;
	return letter === "." || letter === "" ? "M" : letter;
}

function badgeClass(letter: string): string {
	if (letter === "D") return "text-destructive";
	if (letter === "A" || letter === "?") return "text-[var(--tint)]";
	return "text-muted-foreground";
}

/** `dir/` muted, file name in full colour; the whole thing truncates from the end. */
function PathLabel({ path }: { path: string }) {
	const cut = path.lastIndexOf("/");
	const dir = cut >= 0 ? path.slice(0, cut + 1) : "";
	const name = cut >= 0 ? path.slice(cut + 1) : path;
	return (
		<span className="flex min-w-0 items-baseline">
			<span className="shrink-0 text-foreground">{name}</span>
			{dir && <span className="ml-1.5 min-w-0 truncate text-muted-foreground">{dir}</span>}
		</span>
	);
}

const ACTION =
	"minds-pressable shrink-0 rounded-md px-1.5 py-0.5 text-2xs opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-default disabled:opacity-40";

interface ChangeGroupProps {
	title: string;
	changes: GitFileChange[];
	selectedPath?: string | null;
	onOpenFile?: (path: string) => void;
	/** Per-row reversible action (stage / unstage); absent in previews. */
	rowAction?: (change: GitFileChange) => void;
	rowActionLabel?: string;
	secondaryAction?: (change: GitFileChange) => void;
}

export function ChangeGroup({
	title,
	changes,
	selectedPath = null,
	onOpenFile,
	rowAction,
	rowActionLabel,
	secondaryAction,
}: ChangeGroupProps) {
	if (changes.length === 0) return null;
	return (
		<section className="pb-1">
			<h2 className="flex items-center gap-1.5 px-3 pt-2 pb-1 text-2xs font-medium text-muted-foreground">
				<span>{title}</span>
				<span className="rounded-sm bg-muted px-1 tabular-nums">{changes.length}</span>
			</h2>
			<ul>
				{changes.map((change) => {
					const letter = statusLetter(change);
					const selected = selectedPath === change.path;
					return (
						<li key={`${change.index}${change.worktree}${change.path}`}>
							<div
								className={`group mx-1 flex items-center gap-2 rounded-md px-2 py-1 transition-colors ${selected ? "bg-accent" : "hover:bg-accent/60"}`}
							>
								<span
									title={changeLabel(change)}
									className={`w-3 shrink-0 text-center font-mono text-2xs font-semibold ${badgeClass(letter)}`}
								>
									{letter}
								</span>
								<button
									type="button"
									disabled={change.outsideWorkspace || !onOpenFile}
									aria-current={selected ? "true" : undefined}
									title={
										change.outsideWorkspace
											? "仓库内、当前工作区外的文件，无法从工作区打开"
											: change.originalPath
												? `${change.originalPath} → ${change.path}`
												: change.path
									}
									className="min-w-0 flex-1 rounded-sm text-left font-mono text-2xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-default disabled:opacity-70"
									onClick={() => onOpenFile?.(change.path)}
								>
									<PathLabel path={change.path} />
								</button>
								{change.outsideWorkspace && (
									<span
										className="shrink-0 text-2xs text-muted-foreground"
										title="提交会包含此文件"
									>
										工作区外
									</span>
								)}
								{secondaryAction && !change.outsideWorkspace && (
									<button
										type="button"
										className={`${ACTION} text-destructive hover:bg-destructive/10`}
										onClick={() => secondaryAction(change)}
									>
										放弃
									</button>
								)}
								{rowAction && rowActionLabel && (
									<button
										type="button"
										disabled={change.outsideWorkspace}
										title={
											change.outsideWorkspace ? "工作区外的文件请在其他 Git 客户端操作" : undefined
										}
										className={`${ACTION} border border-border bg-card hover:bg-muted`}
										onClick={() => rowAction(change)}
									>
										{rowActionLabel}
									</button>
								)}
							</div>
						</li>
					);
				})}
			</ul>
		</section>
	);
}

/** Shown when git reports no changes at all. */
export function CleanState() {
	return (
		<div className="minds-enter flex flex-1 flex-col items-center justify-center gap-1.5 px-4 py-8 text-center">
			<svg
				aria-hidden="true"
				viewBox="0 0 16 16"
				className="size-5 text-muted-foreground"
				fill="none"
				stroke="currentColor"
				strokeWidth="1.4"
				strokeLinecap="round"
				strokeLinejoin="round"
			>
				<circle cx="8" cy="8" r="6" />
				<path d="m5.5 8.2 1.7 1.7 3.3-3.6" />
			</svg>
			<p className="text-2xs font-medium">工作区干净</p>
			<p className="text-2xs text-muted-foreground">没有未提交的改动；编辑文件后会出现在这里。</p>
		</div>
	);
}
