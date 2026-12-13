import { Button } from "@minds/ui";
import { useState } from "react";
import { isTauriHost } from "../../../bridge";
import { CapabilityPanel, useCapabilities } from "../../settings/ui/capability-section";
import {
	ReplyControls,
	type ReplyOptions,
	usePersonality,
} from "../../settings/ui/personality-section";
import { WizardButton, WizardFrame } from "./wizard-frame";

interface OptionalStepProps {
	step: number;
	onNext: () => void;
	onBack: () => void;
}

export function PreferencesStep({ step, onNext, onBack }: OptionalStepProps) {
	const { snapshot, error, busy, load, save } = usePersonality(onNext);
	const [draft, setDraft] = useState<Partial<ReplyOptions>>({});
	const available = snapshot?.styles.includes(snapshot.style) ?? false;
	const saving = busy && available;
	const value = snapshot && { style: snapshot.style, ...snapshot.prefs, ...draft };
	const changed =
		snapshot &&
		value &&
		(snapshot.style !== value.style ||
			snapshot.prefs.noEmojis !== value.noEmojis ||
			snapshot.prefs.explainWhy !== value.explainWhy ||
			snapshot.prefs.proactive !== value.proactive);

	return (
		<WizardFrame
			step={step}
			title="你希望 AI 怎么回复？"
			description="这些偏好会用于新对话。以后可以在「设置 → 自定义助手」里调整。"
			onBack={saving ? undefined : onBack}
			actions={
				<>
					<WizardButton
						variant={changed ? "secondary" : "primary"}
						disabled={saving}
						onClick={onNext}
					>
						跳过此步
					</WizardButton>
					{changed && (
						<WizardButton disabled={saving} onClick={() => void save(draft)}>
							{saving ? "正在保存…" : "保存并继续"}
						</WizardButton>
					)}
				</>
			}
		>
			{!isTauriHost && (
				<p role="status" className="text-xs text-muted-foreground">
					请在桌面应用中设置回复偏好。
				</p>
			)}
			{busy && !saving && (
				<p role="status" className="text-xs">
					正在读取回复偏好…
				</p>
			)}
			{snapshot && value && available && (
				<ReplyControls
					styles={snapshot.styles}
					value={value}
					disabled={saving}
					onChange={(patch) => setDraft((previous) => ({ ...previous, ...patch }))}
				/>
			)}
			{error && (
				<p role="alert" className="mt-3 break-words text-xs text-destructive">
					{snapshot ? "保存失败，请重试或跳过。" : "无法读取回复偏好。"}
					{error}
				</p>
			)}
			{isTauriHost && !busy && !available && (
				<div className="mt-3 flex items-center gap-2 text-xs text-muted-foreground">
					{!error && <p role="status">暂无可用的回复风格，可以稍后在设置里调整。</p>}
					<Button onClick={() => void load()}>重新读取</Button>
				</div>
			)}
		</WizardFrame>
	);
}

export function CapabilitiesStep({ step, onNext, onBack }: OptionalStepProps) {
	const model = useCapabilities();
	const pending = model.busy !== null && model.busy.action !== "list";
	return (
		<WizardFrame
			step={step}
			title="选择需要的能力"
			description="Minds 只向 AI 推荐已验证的能力。以后可以在「设置 → 工具扩展 → 能力中心」里管理。"
			onBack={pending ? undefined : onBack}
			actions={
				<WizardButton disabled={pending} onClick={onNext}>
					{model.attempted ? "继续" : "跳过此步"}
				</WizardButton>
			}
		>
			<CapabilityPanel model={model} setup />
		</WizardFrame>
	);
}
