import { useEffect, useState } from "react";
import { diagnosticsPath, isTauriHost } from "../../../bridge";

/**
 * Where the log is.
 *
 * The app keeps no telemetry; this is the one place its own diagnostics
 * surface, so a report can point at a file instead of a screenshot.
 */
export function DiagnosticsSection() {
	const [path, setPath] = useState<string | null>(null);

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
		</section>
	);
}
