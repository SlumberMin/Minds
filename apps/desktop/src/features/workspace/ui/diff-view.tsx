import { useEffect, useState } from "react";
import { gitDiff } from "../../../bridge";
import { type DiffLine, diffStats, parseDiff } from "../model/diff-model";

interface DiffViewProps {
	workspaceId: string;
	path: string;
}

type Phase =
	| { state: "loading" }
	| { state: "ready"; lines: DiffLine[] }
	| { state: "empty" }
	| { state: "failed"; message: string };

/**
 * Unified diff of one file against HEAD.
 *
 * Rendered as text rather than in a two-pane editor: `git` already decided what
 * changed, and a second opinion derived from two buffers would disagree on
 * renames, deleted files and binary content — exactly the cases worth showing.
 */
export function DiffView({ workspaceId, path }: DiffViewProps) {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });

	useEffect(() => {
		let cancelled = false;
		setPhase({ state: "loading" });
		void (async () => {
			try {
				const text = await gitDiff(workspaceId, path);
				if (cancelled) return;
				const lines = parseDiff(text);
				setPhase(lines.length === 0 ? { state: "empty" } : { state: "ready", lines });
			} catch (error) {
				if (!cancelled) {
					setPhase({
						state: "failed",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [workspaceId, path]);

	if (phase.state === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取差异…</span>
			</div>
		);
	}

	if (phase.state === "empty") {
		return (
			<div className="flex flex-1 items-center justify-center px-6 text-center">
				<p className="text-2xs text-muted-foreground">
					这个文件与 HEAD 没有差异。它可能是新文件，或只改了未跟踪的内容。
				</p>
			</div>
		);
	}

	if (phase.state === "failed") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 px-6 text-center">
				<p role="alert" className="text-sm">
					无法读取差异。
				</p>
				<p className="text-2xs text-muted-foreground">{phase.message}</p>
			</div>
		);
	}

	const stats = diffStats(phase.lines);
	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-8 shrink-0 items-center gap-3 border-b border-border px-3">
				<span className="truncate font-mono text-2xs">{path}</span>
				<span className="ml-auto shrink-0 text-2xs text-muted-foreground">
					+{stats.added} −{stats.removed}
				</span>
			</div>
			<div className="min-h-0 flex-1 overflow-auto">
				<pre className="min-w-fit py-1 font-mono text-2xs leading-relaxed">
					{/* A diff line is identified by where it sits: the pair of line
					    numbers is stable for as long as the diff is, and unlike the array
					    index it keeps a hunk's identity when a preceding hunk grows. */}
					{phase.lines.map((line) => (
						<DiffRow
							key={`${line.kind}-${line.oldLine ?? "x"}-${line.newLine ?? "x"}`}
							line={line}
						/>
					))}
				</pre>
			</div>
		</div>
	);
}

function DiffRow({ line }: { line: DiffLine }) {
	// Shape, not just colour: a hunk header is set apart by weight, and the
	// gutter numbers carry the position. The tint only reinforces what the
	// leading sign already says.
	const tone =
		line.kind === "added"
			? "bg-primary/10"
			: line.kind === "removed"
				? "bg-destructive/10"
				: line.kind === "hunk"
					? "bg-accent/60"
					: "";
	const sign = line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " ";
	return (
		<div className={`flex ${tone}`}>
			<span className="w-10 shrink-0 pr-2 text-right text-muted-foreground select-none">
				{line.oldLine ?? ""}
			</span>
			<span className="w-10 shrink-0 pr-2 text-right text-muted-foreground select-none">
				{line.newLine ?? ""}
			</span>
			<span className="w-3 shrink-0 text-muted-foreground select-none">{sign}</span>
			<span className="whitespace-pre pr-4">{line.text}</span>
		</div>
	);
}
