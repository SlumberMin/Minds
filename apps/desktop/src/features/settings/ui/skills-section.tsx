import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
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
				<h2 className="text-sm font-semibold">技能</h2>
				<span className="text-2xs text-muted-foreground">{snapshot?.skills.length ?? "—"}</span>
				<Button
					variant="ghost"
					size="sm"
					className="ml-auto"
					loading={busy}
					loadingLabel="正在刷新"
					disabled={!isTauriHost}
					icon={<RefreshCw className="size-3" aria-hidden="true" />}
					onClick={() => void load()}
				>
					刷新
				</Button>
			</div>
			<p className="mb-2 text-2xs leading-relaxed text-muted-foreground">
				由 AI 引擎发现的技能；停用不会删除技能文件，AI 引擎只是不再加载它。
			</p>
			{error && (
				<p role="alert" className="mb-2 text-2xs text-foreground">
					{error}
				</p>
			)}
			{!isTauriHost && (
				<p className="mb-2 text-2xs text-muted-foreground">浏览器预览不读取本机配置。</p>
			)}
			{busy && snapshot === null && (
				<p className="py-2 text-2xs text-muted-foreground">正在读取…</p>
			)}
			{snapshot?.skills.length === 0 && (
				<div className="settings-empty" role="status">
					<strong>{snapshot.warnings.length > 0 ? "没有发现可用技能" : "还没有技能"}</strong>
					<span>AI 引擎发现技能后会显示在这里，可以点刷新重新读取。</span>
				</div>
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
			<Switch
				className="shrink-0"
				label="启用"
				checked={!ignored}
				disabled={busy || !isTauriHost}
				onCheckedChange={() => onToggle()}
			/>
		</li>
	);
}
