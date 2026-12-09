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
			<p className="px-3 py-2 text-2xs text-muted-foreground">
				这个项目没有声明检查（package.json 的 check / test / lint，或 Cargo.toml）。
			</p>
		);
	}

	return (
		<ul className="py-1">
			{presets.map((preset) => {
				const result = results[preset.id];
				const busy = running === preset.id;
				return (
					<li key={preset.id} className="px-2 py-1.5">
						<div className="flex items-center gap-2">
							<span className="min-w-0 flex-1 truncate font-mono text-2xs">{preset.label}</span>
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
								className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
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
