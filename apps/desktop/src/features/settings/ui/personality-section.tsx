import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	type PersonalityPrefs,
	type PersonalitySnapshot,
	personalitySave,
	personalitySnapshot,
} from "../../../bridge";

const STYLE_META: Record<string, { label: string; desc: string }> = {
	concise: { label: "极端简洁", desc: "每句话都值一个 token" },
	friendly: { label: "友好温和", desc: "有温度但不啰嗦" },
	minimal: { label: "极简电报", desc: "能一个词说完绝不用一句" },
	thorough: { label: "详尽审慎", desc: "展示权衡与取舍" },
	reviewer: { label: "代码审查", desc: "只找问题，不动代码" },
};

const REVIEW_OPTIONS = [
	{ value: "relaxed", label: "宽松", desc: "逻辑 + 安全" },
	{ value: "standard", label: "标准", desc: "逻辑 + 安全 + 性能" },
	{ value: "strict", label: "严格", desc: "全量 + 风格" },
] as const;

const COMMENT_OPTIONS = [
	{ value: "english", label: "英文" },
	{ value: "chinese", label: "中文" },
	{ value: "follow", label: "跟随对话" },
] as const;

function segmentClass(selected: boolean): string {
	return `minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40${
		selected ? " is-selected" : ""
	}`;
}

export function PersonalitySection() {
	const [snapshot, setSnapshot] = useState<PersonalitySnapshot | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	const load = useCallback(async () => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await personalitySnapshot());
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	}, []);

	useEffect(() => {
		if (isTauriHost) void load();
	}, [load]);

	const save = async (
		patch: Partial<PersonalityPrefs> & { style?: string; reviewLevel?: string },
	) => {
		if (!snapshot) return;
		setBusy(true);
		setError(null);
		try {
			await personalitySave({
				style: patch.style ?? snapshot.style,
				noEmojis: patch.noEmojis ?? snapshot.prefs.noEmojis,
				explainWhy: patch.explainWhy ?? snapshot.prefs.explainWhy,
				proactive: patch.proactive ?? snapshot.prefs.proactive,
				commentLang: patch.commentLang ?? snapshot.prefs.commentLang,
				reviewLevel: patch.reviewLevel ?? snapshot.reviewLevelKey,
			});
			await load();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
			setBusy(false);
		}
	};

	const currentStyle = snapshot ? (STYLE_META[snapshot.style] ?? null) : null;

	return (
		<section className="border-b border-border px-4 py-4" aria-label="人格配置">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-sm font-semibold">人格配置</h2>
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

			{snapshot && (
				<div className="space-y-4">
					{/* 沟通风格 */}
					<div>
						<div className="mb-1.5 flex items-baseline gap-2">
							<span className="text-2xs text-muted-foreground">沟通风格</span>
							{currentStyle && (
								<span className="text-2xs text-muted-foreground/70">— {currentStyle.desc}</span>
							)}
						</div>
						<div className="minds-segmented flex flex-wrap gap-0.5 p-0.5">
							{snapshot.styles.map((style) => {
								const meta = STYLE_META[style];
								return (
									<button
										key={style}
										type="button"
										aria-pressed={snapshot.style === style}
										title={meta?.desc}
										disabled={busy}
										className={segmentClass(snapshot.style === style)}
										onClick={() => void save({ style })}
									>
										{meta?.label ?? style}
									</button>
								);
							})}
						</div>
					</div>

					{/* 审查严格度 */}
					<fieldset className="flex items-start gap-2">
						<legend className="w-20 shrink-0 pt-0.5 text-2xs text-muted-foreground">
							审查严格度
						</legend>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{REVIEW_OPTIONS.map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={snapshot.reviewLevelKey === option.value}
									title={option.desc}
									disabled={busy}
									className={segmentClass(snapshot.reviewLevelKey === option.value)}
									onClick={() => void save({ reviewLevel: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>

					{/* 偏好开关 */}
					<div className="space-y-2">
						<Switch
							label="不用表情"
							description="除非你明确要求"
							checked={snapshot.prefs.noEmojis}
							disabled={busy}
							onCheckedChange={(checked) => void save({ noEmojis: checked })}
						/>
						<Switch
							label="解释原因"
							description="关键决策说 why，显而易见的跳过"
							checked={snapshot.prefs.explainWhy}
							disabled={busy}
							onCheckedChange={(checked) => void save({ explainWhy: checked })}
						/>
						<Switch
							label="主动建议"
							description="发现更好做法时主动提出"
							checked={snapshot.prefs.proactive}
							disabled={busy}
							onCheckedChange={(checked) => void save({ proactive: checked })}
						/>
					</div>

					{/* 注释语言 */}
					<fieldset className="flex items-center gap-2">
						<legend className="w-20 shrink-0 text-2xs text-muted-foreground">注释语言</legend>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{COMMENT_OPTIONS.map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={snapshot.prefs.commentLang === option.value}
									disabled={busy}
									className={segmentClass(snapshot.prefs.commentLang === option.value)}
									onClick={() => void save({ commentLang: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>

					<p className="text-2xs leading-relaxed text-muted-foreground">
						改动即时生效，写入引擎配置。高级用户也可直接编辑配置文件后运行{" "}
						<code className="rounded bg-accent px-1 font-mono">omp-style compose</code>。
					</p>
				</div>
			)}
		</section>
	);
}
