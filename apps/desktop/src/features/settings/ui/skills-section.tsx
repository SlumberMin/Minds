import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	type SkillSummary,
	type SkillsSnapshot,
	skillsSetIgnored,
	skillsSnapshot,
} from "../../../bridge";

/**
 * Skills discovered by OMP. Ignored skills stay in the list so they can be
 * turned back on; the toggle rewrites the complete `skills.ignoredSkills` list
 * through `omp config set` rather than editing config.yml behind OMP's back.
 */
export function SkillsSection({ workspaceId = null }: { workspaceId?: string | null }) {
	const [snapshot, setSnapshot] = useState<SkillsSnapshot | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	const load = useCallback(async () => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await skillsSnapshot(workspaceId));
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	}, [workspaceId]);

	useEffect(() => {
		if (isTauriHost) void load();
	}, [load]);

	const toggle = async (name: string) => {
		const current = snapshot?.ignored ?? [];
		const next = current.includes(name)
			? current.filter((item) => item !== name)
			: [...current, name];
		setBusy(true);
		setError(null);
		try {
			await skillsSetIgnored(next);
			await load();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
			setBusy(false);
		}
	};

	return (
		<section className="border-b border-border px-4 py-4">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">技能</h2>
				<span className="text-2xs text-muted-foreground">{snapshot?.skills.length ?? "—"}</span>
				<button
					type="button"
					disabled={busy || !isTauriHost}
					className="ml-auto rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
					onClick={() => void load()}
				>
					刷新
				</button>
			</div>
			<p className="mb-2 text-2xs leading-relaxed text-muted-foreground">
				由 OMP 发现的技能；禁用写入 <code>skills.ignoredSkills</code>，不影响技能文件。
			</p>
			{error && (
				<p role="alert" className="mb-2 text-2xs text-foreground">
					{error}
				</p>
			)}
			{!isTauriHost && (
				<p className="mb-2 text-2xs text-muted-foreground">浏览器预览不读取本机 OMP 配置。</p>
			)}
			{busy && snapshot === null && (
				<p className="py-2 text-2xs text-muted-foreground">正在读取…</p>
			)}
			{snapshot?.skills.length === 0 && (
				<p className="py-2 text-2xs text-muted-foreground">
					{snapshot.warnings.length > 0 ? "没有发现可用技能。" : "还没有技能。"}
				</p>
			)}
			<ul className="divide-y divide-border/60">
				{snapshot?.skills.map((skill) => (
					<SkillRow
						key={`${skill.source}:${skill.name}`}
						skill={skill}
						ignored={snapshot.ignored.includes(skill.name)}
						busy={busy}
						onToggle={() => void toggle(skill.name)}
					/>
				))}
			</ul>
			{snapshot && snapshot.warnings.length > 0 && (
				<div className="mt-2 space-y-0.5">
					{[...new Set(snapshot.warnings)].map((warning) => (
						<p key={warning} className="text-2xs text-muted-foreground">
							警告：{warning}
						</p>
					))}
				</div>
			)}
		</section>
	);
}

function SkillRow({
	skill,
	ignored,
	busy,
	onToggle,
}: {
	skill: SkillSummary;
	ignored: boolean;
	busy: boolean;
	onToggle: () => void;
}) {
	return (
		<li className="flex items-center gap-3 py-1.5">
			<div className="min-w-0 flex-1">
				<div className="flex items-baseline gap-2">
					<span className="truncate text-2xs">{skill.name}</span>
					<span className="shrink-0 text-2xs text-muted-foreground">{skill.source}</span>
					{skill.hide && <span className="shrink-0 text-2xs text-muted-foreground">隐藏</span>}
				</div>
				<p className="truncate text-2xs text-muted-foreground" title={skill.description}>
					{skill.description || skill.filePath}
				</p>
			</div>
			<button
				type="button"
				disabled={busy || !isTauriHost}
				aria-pressed={!ignored}
				className="shrink-0 rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
				onClick={onToggle}
			>
				{ignored ? "启用" : "禁用"}
			</button>
		</li>
	);
}
