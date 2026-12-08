import { type CSSProperties, useEffect, useState } from "react";
import { diagnosticsPath, diagnosticsReport, isTauriHost } from "../../../bridge";
import { saveDiagnostics } from "../../../bridge/settings";
import { Button } from "../../../components/ui/button";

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
				<Button
					size="sm"
					disabled={!isTauriHost}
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
					{copied ? <CheckMark /> : "复制诊断信息"}
				</Button>
				{isTauriHost && (
					<Button
						size="sm"
						loading={saving}
						loadingLabel="正在保存报告"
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
						{saving ? "正在保存报告" : "保存报告…"}
					</Button>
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

/**
 * The confirmation glyph: a check that draws itself along its own stroke.
 *
 * The path length is 14 (a 8-unit tick), so the dash offset matches the
 * geometry and the stroke completes exactly as the animation ends.
 */
function CheckMark() {
	return (
		<svg
			width="12"
			height="12"
			viewBox="0 0 12 12"
			aria-hidden="true"
			className="minds-check-draw"
			style={{ "--check-length": 14 } as CSSProperties}
		>
			<path
				d="M2.5 6.5 L5 9 L9.5 3.5"
				fill="none"
				stroke="currentColor"
				strokeWidth="1.5"
				strokeLinecap="round"
				strokeLinejoin="round"
			/>
		</svg>
	);
}
