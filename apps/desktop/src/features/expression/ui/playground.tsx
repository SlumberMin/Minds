/**
 * Expression Playground (dev only): `bun run dev:web`, then open
 * `/?playground=expression`. Every expression, intensity, personality and
 * motion level on the real renderer, with pause/resume.
 */

import {
	AGENT_EXPRESSIONS,
	type AgentExpression,
	claimedEvent,
	currentExpression,
	EXPRESSION_INTENSITIES,
	type ExpressionIntensity,
	factEvent,
	initialScheduler,
	type MotionLevel,
	nextDeadline,
	PERSONALITY_IDS,
	type PersonalityId,
	resolvePersonality,
	schedule,
} from "@minds/expression";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { useReducedMotion } from "../model/use-reduced-motion";
import { ExpressionSurface } from "./expression-surface";

const LABELS: Record<AgentExpression, string> = {
	greeting: "问候",
	thinking: "思考",
	working: "执行",
	success: "成功",
	celebrate: "庆祝",
	attention: "需要关注",
	error: "错误",
	idle: "待机",
};
const PERSONALITY_LABELS: Record<PersonalityId, string> = {
	rational: "理性",
	creative: "创意",
	minimal: "极简",
	custom: "自定义",
};
const INTENSITY_LABELS: Record<ExpressionIntensity, string> = {
	subtle: "轻",
	normal: "标准",
	emphatic: "强调",
};
const LEVEL_LABELS: Record<MotionLevel, string> = {
	subtle: "克制",
	normal: "标准",
	expressive: "丰富",
};

function Segmented<T extends string>(props: {
	label: string;
	value: T;
	options: readonly T[];
	names: Record<T, string>;
	onChange: (value: T) => void;
}): ReactNode {
	return (
		<fieldset className="flex items-center gap-3">
			<legend className="sr-only">{props.label}</legend>
			<span className="w-16 text-xs text-muted-foreground">{props.label}</span>
			<div className="flex gap-1 rounded-lg bg-muted p-0.5">
				{props.options.map((option) => (
					<button
						key={option}
						type="button"
						aria-pressed={option === props.value}
						onClick={() => props.onChange(option)}
						className={`rounded-md px-2.5 py-1 text-xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none ${
							option === props.value
								? "bg-background text-foreground shadow-sm"
								: "text-muted-foreground"
						}`}
					>
						{props.names[option]}
					</button>
				))}
			</div>
		</fieldset>
	);
}

export function ExpressionPlayground() {
	const [scheduler, setScheduler] = useState(initialScheduler);
	const [tick, setTick] = useState(0);
	const [intensity, setIntensity] = useState<ExpressionIntensity>("normal");
	const [personalityId, setPersonalityId] = useState<PersonalityId>("rational");
	const [level, setLevel] = useState<MotionLevel>("normal");
	const [enabled, setEnabled] = useState(true);
	const [paused, setPaused] = useState(false);
	const [refusal, setRefusal] = useState<string | null>(null);
	const reducedMotion = useReducedMotion();

	// Recomputed every render; `tick` re-renders when a transient expression ends.
	const active = currentExpression(scheduler, performance.now());

	// Re-render when a transient expression ends, so the sustained state shows again.
	// biome-ignore lint/correctness/useExhaustiveDependencies: `tick` re-arms the timer after it fires.
	useEffect(() => {
		const deadline = nextDeadline(scheduler, performance.now());
		if (deadline === null) return;
		const timer = window.setTimeout(() => setTick((n) => n + 1), deadline - performance.now() + 16);
		return () => window.clearTimeout(timer);
	}, [scheduler, tick]);

	const personality = useMemo(
		() => resolvePersonality(personalityId, { colorToken: "--aes-core-creative", wobble: 0.6 }),
		[personalityId],
	);
	const preferences = useMemo(
		() => ({ enabled, level, reducedMotion }),
		[enabled, level, reducedMotion],
	);

	const play = (expression: AgentExpression) => {
		const at = performance.now();
		setRefusal(null);
		setScheduler((state) =>
			schedule(
				state,
				factEvent(expression, { sessionId: "playground", intensity, source: "system" }, at),
				at,
			),
		);
	};

	const claimSuccess = () => {
		const event = claimedEvent("success", { source: "extension" }, performance.now());
		setRefusal(event ? "未拦截（不应出现）" : "已拒绝：Agent 不能自己声明成功，只有运行结果可以。");
	};

	return (
		<main className="flex h-full min-h-screen flex-col items-center gap-8 overflow-auto bg-background px-6 py-10 text-foreground">
			<header className="text-center">
				<h1 className="text-base font-medium">Agent Expression Playground</h1>
				<p className="text-xs text-muted-foreground">
					当前：{LABELS[active.expression]}
					{reducedMotion ? " · 系统已开启减少动态效果" : ""}
				</p>
			</header>

			<section className="flex items-end gap-12">
				<ExpressionSurface
					active={active}
					personality={personality}
					preferences={preferences}
					size={240}
					paused={paused}
				/>
				<div className="flex flex-col items-center gap-2 pb-8">
					<ExpressionSurface
						active={active}
						personality={personality}
						preferences={preferences}
						surface="dock"
						size={40}
						paused={paused}
						caption={false}
					/>
					<span className="text-2xs text-muted-foreground">Dock</span>
				</div>
			</section>

			<section className="grid grid-cols-4 gap-2" aria-label="表达">
				{AGENT_EXPRESSIONS.map((expression) => (
					<button
						key={expression}
						type="button"
						onClick={() => play(expression)}
						className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					>
						{LABELS[expression]}
					</button>
				))}
			</section>

			<section className="flex flex-col gap-3">
				<Segmented
					label="强度"
					value={intensity}
					options={EXPRESSION_INTENSITIES}
					names={INTENSITY_LABELS}
					onChange={setIntensity}
				/>
				<Segmented
					label="个性"
					value={personalityId}
					options={PERSONALITY_IDS}
					names={PERSONALITY_LABELS}
					onChange={setPersonalityId}
				/>
				<Segmented
					label="动效"
					value={level}
					options={["subtle", "normal", "expressive"] as const}
					names={LEVEL_LABELS}
					onChange={setLevel}
				/>
				<div className="flex gap-2">
					<button
						type="button"
						aria-pressed={paused}
						onClick={() => setPaused((p) => !p)}
						className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent"
					>
						{paused ? "恢复" : "暂停"}
					</button>
					<button
						type="button"
						aria-pressed={!enabled}
						onClick={() => setEnabled((v) => !v)}
						className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent"
					>
						{enabled ? "关闭动画" : "开启动画"}
					</button>
					<button
						type="button"
						onClick={claimSuccess}
						className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent"
					>
						模拟 Agent 自称成功
					</button>
				</div>
				{refusal ? <p className="text-xs text-muted-foreground">{refusal}</p> : null}
			</section>
		</main>
	);
}
