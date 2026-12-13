import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	type PersonalitySaveInput,
	type PersonalitySnapshot,
	personalitySave,
	personalitySnapshot,
} from "../../../bridge";

const STYLE_META: Record<string, { label: string; desc: string }> = {
	concise: { label: "简洁直接", desc: "先给答案，再说要点。" },
	friendly: { label: "友好温和", desc: "用自然、温和的语气交流。" },
	minimal: { label: "极简", desc: "用尽量少的文字给出结论。" },
	thorough: { label: "详细说明", desc: "解释不同做法的取舍和适用条件。" },
	reviewer: { label: "代码审查", desc: "先指出问题，不主动修改代码。" },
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

/** Settings save each edit. Setup keeps a draft and advances only after a successful save. */
export function usePersonality(onSaved?: () => void) {
	const [snapshot, setSnapshot] = useState<PersonalitySnapshot | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(isTauriHost);

	const load = useCallback(async () => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await personalitySnapshot());
		} catch (failure) {
			setSnapshot(null);
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	}, []);

	useEffect(() => {
		if (isTauriHost) void load();
	}, [load]);

	const save = async (patch: Partial<PersonalitySaveInput>) => {
		if (!snapshot || busy) return;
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
			if (onSaved) onSaved();
			else await load();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	return { snapshot, busy, error, load, save };
}

export type ReplyOptions = Pick<
	PersonalitySaveInput,
	"style" | "noEmojis" | "explainWhy" | "proactive"
>;

export function ReplyControls({
	styles,
	value,
	disabled,
	onChange,
}: {
	styles: string[];
	value: ReplyOptions;
	disabled: boolean;
	onChange: (change: Partial<ReplyOptions>) => void;
}) {
	const currentStyle = STYLE_META[value.style];
	return (
		<div className="space-y-4">
			<fieldset className="min-w-0">
				<legend className="mb-1.5 text-xs text-muted-foreground">回复风格</legend>
				<div className="minds-segmented flex-wrap gap-0.5 p-0.5">
					{styles.map((style) => (
						<button
							key={style}
							type="button"
							aria-pressed={value.style === style}
							title={STYLE_META[style]?.desc}
							disabled={disabled}
							className={segmentClass(value.style === style)}
							onClick={() => onChange({ style })}
						>
							{STYLE_META[style]?.label ?? style}
						</button>
					))}
				</div>
				<p className="mt-2 text-xs text-muted-foreground" aria-live="polite">
					{styles.length === 0 ? "暂无可选的回复风格。" : currentStyle?.desc}
				</p>
			</fieldset>
			<div className="space-y-3 **:data-checked:bg-foreground **:data-checked:text-foreground">
				<Switch
					label="不用表情"
					checked={value.noEmojis}
					disabled={disabled}
					onCheckedChange={(noEmojis) => onChange({ noEmojis })}
				/>
				<Switch
					label="解释关键决定的原因"
					checked={value.explainWhy}
					disabled={disabled}
					onCheckedChange={(explainWhy) => onChange({ explainWhy })}
				/>
				<Switch
					label="有更好的做法时主动建议"
					checked={value.proactive}
					disabled={disabled}
					onCheckedChange={(proactive) => onChange({ proactive })}
				/>
			</div>
		</div>
	);
}

export function PersonalitySection() {
	const { snapshot, busy, error, load, save } = usePersonality();

	return (
		<section className="border-b border-border px-4 py-4" aria-label="回复偏好">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-sm font-semibold">回复偏好</h2>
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
					<ReplyControls
						styles={snapshot.styles}
						value={{ style: snapshot.style, ...snapshot.prefs }}
						disabled={busy}
						onChange={save}
					/>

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
						偏好保存在 Minds 中，重新打开会话后生效。单独启动引擎时仍使用原有配置。
					</p>
				</div>
			)}
		</section>
	);
}
