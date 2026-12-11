import { useCallback, useEffect, useRef, useState } from "react";
import {
	type CheckPreset,
	type CheckResult,
	type GitFileChange,
	listProjectChecks,
	runProjectCheck,
} from "../../../bridge";
import { useGitStatusStore } from "../model/git-status-store";

/** A result plus the change set it was taken against. */
type Stamped = CheckResult & { version: string };

/**
 * A fingerprint of the working tree as git sees it. Any staged, unstaged or
 * untracked change alters it, which is what makes an older result stale.
 */
export function changeSetVersion(changes: readonly GitFileChange[] | null): string {
	if (changes === null) return "unknown";
	return changes
		.map((change) => `${change.index}${change.worktree}:${change.path}`)
		.sort()
		.join("|");
}

/**
 * Project preset checks (issue #10).
 *
 * The list comes from the host, which reads the project's own manifests; the
 * verdict shown is the real exit status the host observed, never a guess.
 */
const STATUS_LABEL: Record<CheckResult["status"], string> = {
	passed: "通过",
	failed: "失败",
	"timed-out": "超时",
	"not-started": "无法启动",
};

export function ChecksPanel({ workspaceId }: { workspaceId: string }) {
	const [presets, setPresets] = useState<CheckPreset[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [running, setRunning] = useState<string | null>(null);
	const [results, setResults] = useState<Record<string, Stamped>>({});
	// What the files looked like: a result taken against another change set is
	// stale (audit 2026-12-09). Git status is the cheapest version we have.
	const changes = useGitStatusStore((state) =>
		state.workspaceId === workspaceId ? (state.repository?.changes ?? null) : null,
	);
	const version = changeSetVersion(changes);
	const current = useRef(workspaceId);
	current.current = workspaceId;

	const load = useCallback(() => {
		setPresets(null);
		setError(null);
		void listProjectChecks(workspaceId)
			.then(setPresets)
			.catch((failure: unknown) =>
				setError(failure instanceof Error ? failure.message : String(failure)),
			);
	}, [workspaceId]);

	useEffect(() => {
		setResults({});
		load();
	}, [load]);

	const run = async (id: string): Promise<void> => {
		setRunning(id);
		try {
			const ranIn = workspaceId;
			const ranAt = version;
			const result = await runProjectCheck(ranIn, id);
			// A run from a workspace the user has since left must not paint here.
			if (current.current !== ranIn) return;
			setResults((previous) => ({ ...previous, [id]: { ...result, version: ranAt } }));
		} catch (failure) {
			if (current.current !== workspaceId) return;
			setResults((previous) => ({
				...previous,
				[id]: {
					version,
					id,
					status: "not-started",
					exitCode: null,
					durationMs: 0,
					output: failure instanceof Error ? failure.message : String(failure),
				},
			}));
		} finally {
			setRunning(null);
		}
	};

	if (error) {
		return (
			<div className="px-3 py-2">
				<p role="alert" className="text-2xs text-destructive">
					读取检查失败：{error}
				</p>
				<button
					type="button"
					className="mt-1.5 rounded-md border border-border px-2 py-1 text-2xs hover:bg-accent"
					onClick={load}
				>
					重试
				</button>
			</div>
		);
	}
	if (presets === null) {
		return (
			<p className="px-3 py-2 text-2xs text-muted-foreground" aria-busy="true">
				正在读取项目检查…
			</p>
		);
	}
	if (presets.length === 0) {
		return (
			<div className="minds-enter flex flex-col items-center gap-1 px-4 py-8 text-center">
				<p className="text-2xs font-medium">没有项目检查</p>
				<p className="text-2xs leading-relaxed text-muted-foreground">
					在 package.json 声明 check / test / lint 脚本，或添加 Cargo.toml。
				</p>
			</div>
		);
	}

	return (
		<ul className="py-1">
			{presets.map((preset) => {
				const result = results[preset.id];
				const busy = running === preset.id;
				return (
					<li
						key={preset.id}
						className="mx-1 rounded-md px-2 py-1.5 transition-colors hover:bg-accent/60"
					>
						<div className="flex items-center gap-2">
							<span
								aria-hidden="true"
								className={`size-1.5 shrink-0 rounded-full ${
									busy
										? "animate-pulse bg-[var(--tint)]"
										: !result
											? "bg-border"
											: result.status === "passed"
												? result.version !== version
													? "bg-muted-foreground"
													: "bg-[var(--tint)]"
												: "bg-destructive"
								}`}
							/>
							<span className="min-w-0 flex-1 truncate font-mono text-2xs">{preset.label}</span>
							{result && !busy && result.durationMs > 0 && (
								<span className="shrink-0 text-2xs text-muted-foreground tabular-nums">
									{result.durationMs < 1000
										? `${result.durationMs} ms`
										: `${(result.durationMs / 1000).toFixed(1)} s`}
								</span>
							)}
							{result && !busy && (
								<span
									role="status"
									className={
										result.status === "passed"
											? "text-2xs text-muted-foreground"
											: "text-2xs text-destructive"
									}
								>
									{result.version !== version ? "已过期 · " : ""}
									{STATUS_LABEL[result.status]}
									{result.exitCode !== null &&
										result.exitCode !== 0 &&
										` · exit ${result.exitCode}`}
								</span>
							)}
							<button
								type="button"
								disabled={running !== null}
								className="minds-pressable rounded-md border border-border bg-card px-2 py-0.5 text-2xs hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
								onClick={() => void run(preset.id)}
							>
								{busy ? "运行中…" : result ? "重新运行" : "运行"}
							</button>
						</div>
						{result && !busy && result.status !== "passed" && result.output && (
							<pre className="mt-1 max-h-40 overflow-auto rounded-md border border-border p-1.5 font-mono text-2xs whitespace-pre-wrap">
								{result.output.slice(-4000)}
							</pre>
						)}
					</li>
				);
			})}
		</ul>
	);
}
