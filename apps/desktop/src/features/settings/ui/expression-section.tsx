import { type MotionLevel, resolvePersonality } from "@minds/expression";
import { Switch } from "@minds/ui";
import { useMemo } from "react";
import { useExpressionStore } from "../../expression/model/expression.store";
import {
	type ExpressionSettings,
	useExpressionPreferences,
} from "../../expression/model/preferences.store";
import { useReducedMotion } from "../../expression/model/use-reduced-motion";
import { AgentCore } from "../../expression/ui/agent-core";

const LEVELS: { value: MotionLevel; label: string }[] = [
	{ value: "subtle", label: "克制" },
	{ value: "normal", label: "标准" },
	{ value: "expressive", label: "丰富" },
];

const PERSONALITIES: { value: ExpressionSettings["personality"]; label: string }[] = [
	{ value: "rational", label: "理性" },
	{ value: "creative", label: "创意" },
	{ value: "minimal", label: "极简" },
];

const segmentClass = (selected: boolean) =>
	`minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40${
		selected ? " is-selected" : ""
	}`;

/** Agent Core preferences: stored in this app, never in the runtime's config. */
export function ExpressionSection() {
	const { enabled, level, personality, update } = useExpressionPreferences();
	const active = useExpressionStore((s) => s.active);
	const reducedMotion = useReducedMotion();
	const params = useMemo(() => resolvePersonality(personality), [personality]);
	const preferences = useMemo(
		() => ({ enabled, level, reducedMotion }),
		[enabled, level, reducedMotion],
	);

	return (
		<section className="border-b border-border px-4 py-4" aria-label="Agent 表达">
			<h2 className="mb-2 text-sm font-semibold">Agent 表达</h2>
			<div className="flex items-center gap-6">
				<div className="flex-1 space-y-2">
					<div className="flex items-center gap-2">
						<span className="w-16 shrink-0 text-2xs text-muted-foreground">动画</span>
						<Switch
							checked={enabled}
							onCheckedChange={(value: boolean) => update({ enabled: value })}
							label="Agent 表达动画"
						/>
					</div>
					<fieldset className="flex items-center gap-2">
						<legend className="sr-only">动效强度</legend>
						<span aria-hidden="true" className="w-16 shrink-0 text-2xs text-muted-foreground">
							动效强度
						</span>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{LEVELS.map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={level === option.value}
									disabled={!enabled}
									className={segmentClass(level === option.value)}
									onClick={() => update({ level: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>
					<fieldset className="flex items-center gap-2">
						<legend className="sr-only">视觉个性</legend>
						<span aria-hidden="true" className="w-16 shrink-0 text-2xs text-muted-foreground">
							视觉个性
						</span>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{PERSONALITIES.map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={personality === option.value}
									className={segmentClass(personality === option.value)}
									onClick={() => update({ personality: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>
				</div>
				<AgentCore
					active={active}
					personality={params}
					preferences={preferences}
					size={72}
					label="Agent 表达预览"
				/>
			</div>
			<p className="mt-2 text-2xs leading-relaxed text-muted-foreground">
				导航栏的光球会跟随 Agent 的真实状态变化。成功和错误只由运行结果触发，Agent
				不能自己声明。系统开启「减少动态效果」时只显示静止画面。
			</p>
		</section>
	);
}
