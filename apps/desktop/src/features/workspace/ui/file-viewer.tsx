import { useEffect, useState } from "react";
import { readWorkspaceFile } from "../../../bridge";

interface FileViewerProps {
	workspaceId: string;
	path: string | null;
}

type ViewerState =
	| { phase: "empty" }
	| { phase: "loading" }
	| { phase: "ready"; text: string; lines: number }
	| { phase: "error"; message: string };

/**
 * Read-only file viewer.
 *
 * Phase 3.2 only needs to *show* a file; editing arrives with Monaco (3.3). Text
 * is rendered inside `<pre>` rather than as HTML, so file contents cannot
 * become markup.
 */
export function FileViewer({ workspaceId, path }: FileViewerProps) {
	const [state, setState] = useState<ViewerState>({ phase: "empty" });

	useEffect(() => {
		if (!path) {
			setState({ phase: "empty" });
			return;
		}
		let cancelled = false;
		setState({ phase: "loading" });
		void (async () => {
			try {
				const text = await readWorkspaceFile(workspaceId, path);
				if (!cancelled) {
					setState({ phase: "ready", text, lines: text.split("\n").length });
				}
			} catch (error) {
				if (!cancelled) {
					setState({
						phase: "error",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [workspaceId, path]);

	if (state.phase === "empty") {
		return (
			<div className="flex flex-1 items-center justify-center">
				<p className="text-2xs text-muted-foreground">从左侧选择文件查看。</p>
			</div>
		);
	}

	if (state.phase === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center" aria-busy="true">
				<p className="text-2xs text-muted-foreground">正在读取…</p>
			</div>
		);
	}

	if (state.phase === "error") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1.5 px-6 text-center">
				<p role="alert" className="text-sm">
					无法打开这个文件。
				</p>
				<p className="max-w-md text-2xs leading-relaxed text-muted-foreground">{state.message}</p>
			</div>
		);
	}

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
				<span className="truncate font-mono text-2xs">{path}</span>
				<span className="ml-auto shrink-0 text-2xs text-muted-foreground">{state.lines} 行</span>
			</div>
			<div className="min-h-0 flex-1 overflow-auto">
				<pre className="px-3 py-2 font-mono text-2xs leading-relaxed">
					<code>{state.text}</code>
				</pre>
			</div>
		</div>
	);
}
