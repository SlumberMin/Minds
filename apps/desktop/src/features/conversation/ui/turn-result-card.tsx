import { FileDiff, History, ListChecks, TriangleAlert } from "lucide-react";
import { outsideScope } from "../model/turn-changes";
import type { OpenPathHandler } from "./tool-call-item";
import { useDisclosure } from "./transcript-disclosure";

const FILE_PREVIEW = 3;

/**
 * What a finished turn changed, with the next step for each file (07: the
 * "modify → Diff → verify → result or restore" path on one card).
 *
 * Diff opens the change; History opens the file in the workspace, where its
 * snapshots (including the pre-write one the host took on approval) can be
 * restored. Checks run from the workspace's 检查 tab against the same files.
 */
export function TurnResultCard({
	turnKey,
	files,
	goal,
	cwd,
	onOpenPath,
}: {
	turnKey: string;
	files: readonly string[];
	/** goalGate: the user's request this turn answered. */
	goal: string | null;
	/** The task's directory; writes outside it are flagged (reviewGate). */
	cwd: string | null;
	onOpenPath?: OpenPathHandler;
}) {
	const [expanded, toggle] = useDisclosure(`files:${turnKey}`);
	if (files.length === 0) return null;
	const outside = files.filter((path) => outsideScope(path, cwd));
	const first = files.find((path) => !outsideScope(path, cwd));
	return (
		<section aria-label="本回合改动" className="min-w-0 py-1">
			<header className="flex flex-wrap items-baseline gap-2">
				<h3 className="text-xs font-medium">本回合改动</h3>
				<span className="text-xs text-muted-foreground tabular-nums">{files.length} 个文件</span>
				{onOpenPath && first && (
					<button
						type="button"
						className="minds-segment ml-auto inline-flex items-center gap-1 px-2 py-0.5 text-2xs hover:text-foreground"
						onClick={() => onOpenPath(first, "checks")}
					>
						<ListChecks size={14} strokeWidth={1.5} aria-hidden="true" /> 运行检查
					</button>
				)}
			</header>
			{goal && (
				<p className="mt-1 line-clamp-2 text-2xs text-muted-foreground" title={goal}>
					目标：{goal}
				</p>
			)}
			{outside.length > 0 && (
				<p role="alert" className="mt-1 flex items-center gap-1 text-2xs text-destructive">
					<TriangleAlert size={14} strokeWidth={1.5} aria-hidden="true" />
					{outside.length} 个文件在任务目录之外
				</p>
			)}
			<ul className="mt-2 space-y-1">
				{(expanded ? files : files.slice(0, FILE_PREVIEW)).map((path) => (
					<li key={path} className="flex items-center gap-2">
						<span className="min-w-0 flex-1 truncate font-mono text-2xs" title={path}>
							{path}
						</span>
						{onOpenPath && (
							<>
								<button
									type="button"
									className="minds-segment inline-flex items-center gap-1 px-2 py-0.5 text-2xs hover:text-foreground"
									onClick={() => onOpenPath(path, "diff")}
								>
									<FileDiff size={14} strokeWidth={1.5} aria-hidden="true" /> 查看差异
								</button>
								<button
									type="button"
									className="minds-segment inline-flex items-center gap-1 px-2 py-0.5 text-2xs hover:text-foreground"
									onClick={() => onOpenPath(path, "file")}
								>
									<History size={14} strokeWidth={1.5} aria-hidden="true" /> 历史与恢复
								</button>
							</>
						)}
					</li>
				))}
			</ul>
			{files.length > FILE_PREVIEW && (
				<button
					type="button"
					aria-expanded={expanded}
					onClick={toggle}
					className="mt-1 rounded-md px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none active:bg-muted"
				>
					{expanded ? "收起文件列表" : `查看其余 ${files.length - FILE_PREVIEW} 个文件`}
				</button>
			)}
		</section>
	);
}
