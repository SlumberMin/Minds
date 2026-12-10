import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	type PersonalityPrefs,
	type PersonalitySnapshot,
	personalitySave,
	personalitySnapshot,
} from "../../../bridge";

const STYLE_LABELS: Record<string, string> = {
	concise: "极端简洁",
	friendly: "友好温和",
	minimal: "极简电报",
	thorough: "详尽审慎",
	reviewer: "代码审查",
};

const REVIEW_LABELS: Record<string, string> = {
	relaxed: "宽松",
	standard: "标准",
	strict: "严格",
};

const COMMENT_LABELS: Record<string, string> = {
	english: "英文",
	chinese: "中文",
	follow: "跟随对话",
};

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
				reviewLevel: patch.reviewLevel ?? snapshot.reviewLevel,
			});
			await load();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
			setBusy(false);
		}
	};

	return (
		<section className="border-b border-border px-4 py-4" aria-label="人格配置">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					人格配置
				</h2>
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
				调整 AI 助手的沟通风格与偏好。改动会立即写入引擎配置。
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
			{snapshot && (
				<div className="space-y-3">
					<fieldset className="flex items-center gap-2">
						<legend className="w-20 shrink-0 text-2xs text-muted-foreground">沟通风格</legend>
						<div className="minds-segmented flex flex-wrap gap-0.5 p-0.5">
							{snapshot.styles.map((style) => (
								<button
									key={style}
									type="button"
									aria-pressed={snapshot.style === style}
									disabled={busy}
									className={segmentClass(snapshot.style === style)}
									onClick={() => void save({ style })}
								>
									{STYLE_LABELS[style] ?? style}
								</button>
							))}
						</div>
					</fieldset>

					<fieldset className="flex items-center gap-2">
						<legend className="w-20 shrink-0 text-2xs text-muted-foreground">审查严格度</legend>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{(["relaxed", "standard", "strict"] as const).map((level) => (
								<button
									key={level}
									type="button"
									aria-pressed={snapshot.reviewLevel.includes(
										level === "relaxed" ? "Relaxed" : level === "strict" ? "Strict" : "Standard",
									)}
									disabled={busy}
									className={segmentClass(
										snapshot.reviewLevel.includes(
											level === "relaxed" ? "Relaxed" : level === "strict" ? "Strict" : "Standard",
										),
									)}
									onClick={() => void save({ reviewLevel: level })}
								>
									{REVIEW_LABELS[level]}
								</button>
							))}
						</div>
					</fieldset>

					<div className="flex items-center gap-2">
						<span className="w-20 shrink-0 text-2xs text-muted-foreground">不用表情</span>
						<button
							type="button"
							aria-pressed={snapshot.prefs.noEmojis}
							disabled={busy}
							className="minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40"
							onClick={() => void save({ noEmojis: !snapshot.prefs.noEmojis })}
						>
							{snapshot.prefs.noEmojis ? "已启用" : "已关闭"}
						</button>
					</div>

					<div className="flex items-center gap-2">
						<span className="w-20 shrink-0 text-2xs text-muted-foreground">解释原因</span>
						<button
							type="button"
							aria-pressed={snapshot.prefs.explainWhy}
							disabled={busy}
							className="minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40"
							onClick={() => void save({ explainWhy: !snapshot.prefs.explainWhy })}
						>
							{snapshot.prefs.explainWhy ? "已启用" : "已关闭"}
						</button>
					</div>

					<div className="flex items-center gap-2">
						<span className="w-20 shrink-0 text-2xs text-muted-foreground">主动建议</span>
						<button
							type="button"
							aria-pressed={snapshot.prefs.proactive}
							disabled={busy}
							className="minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40"
							onClick={() => void save({ proactive: !snapshot.prefs.proactive })}
						>
							{snapshot.prefs.proactive ? "已启用" : "已关闭"}
						</button>
					</div>

					<fieldset className="flex items-center gap-2">
						<legend className="w-20 shrink-0 text-2xs text-muted-foreground">注释语言</legend>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{(["english", "chinese", "follow"] as const).map((lang) => (
								<button
									key={lang}
									type="button"
									aria-pressed={snapshot.prefs.commentLang === lang}
									disabled={busy}
									className={segmentClass(snapshot.prefs.commentLang === lang)}
									onClick={() => void save({ commentLang: lang })}
								>
									{COMMENT_LABELS[lang]}
								</button>
							))}
						</div>
					</fieldset>
				</div>
			)}
		</section>
	);
}
