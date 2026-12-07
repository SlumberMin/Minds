import { useEffect, useState } from "react";
import { diagnosticsPath, diagnosticsReport, isTauriHost } from "../../../bridge";
import { saveDiagnostics } from "../../../bridge/settings";

/**
 * Where the log is.
 *
 * The app keeps no telemetry; this is the one place its own diagnostics
 * surface, so a report can point at a file instead of a screenshot.
 */
export function DiagnosticsSection() {
	const [path, setPath] = useState<string | null>(null);
	const [copied, setCopied] = useState(false);
	const [saving, setSaving] = useState(false);
	const [savedPath, setSavedPath] = useState<string | null>(null);
	const [saveFailed, setSaveFailed] = useState(false);

	useEffect(() => {
		let cancelled = false;
		void (async () => {
			if (!isTauriHost) return;
			try {
				const resolved = await diagnosticsPath();
				if (!cancelled) setPath(resolved);
			} catch {
				// A missing log is not worth an error banner.
			}
		})();
		return () => {
			cancelled = true;
		};
	}, []);

	return (
		<section className="border-b border-border px-4 py-4">
			<h2 className="mb-1.5 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				诊断
			</h2>
			<p className="text-2xs leading-relaxed text-muted-foreground">
				Minds 不发送任何遥测。运行时的启动、重启与失败会写进本地日志，反馈问题时附上即可。
			</p>
			{path && <p className="mt-1.5 font-mono text-2xs break-all">{path}</p>}
			<div className="mt-2 flex items-center gap-2">
				<button
					type="button"
					disabled={!isTauriHost}
					className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
					onClick={() => {
						void (async () => {
							try {
								// Copied rather than written to a file the user has to find:
								// the next step is pasting it into a message, and the clipboard is
								// where that starts.
								await navigator.clipboard.writeText(await diagnosticsReport());
								setCopied(true);
							} catch {
								setCopied(false);
							}
						})();
					}}
				>
					复制诊断信息
				</button>
				{isTauriHost && (
					<button
						type="button"
						disabled={saving}
						className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						onClick={() => {
							void (async () => {
								setSaving(true);
								try {
									// Dynamic import keeps the browser preview from touching the
									// dialog plugin at all, same as the workspace folder picker.
									const { open } = await import("@tauri-apps/plugin-dialog");
									const directory = await open({ directory: true, multiple: false });
									if (typeof directory !== "string") return;
									setSavedPath(await saveDiagnostics(directory));
									setSaveFailed(false);
								} catch {
									setSaveFailed(true);
									setSavedPath(null);
								} finally {
									setSaving(false);
								}
							})();
						}}
					>
						{saving ? "保存中…" : "保存报告…"}
					</button>
				)}
				{copied && <span className="text-2xs text-muted-foreground">已复制</span>}
			</div>
			{savedPath && (
				<p className="mt-1.5 font-mono text-2xs break-all text-muted-foreground">
					已保存：{savedPath}
				</p>
			)}
			{saveFailed && <p className="mt-1.5 text-2xs text-destructive">报告保存失败。</p>}
		</section>
	);
}
