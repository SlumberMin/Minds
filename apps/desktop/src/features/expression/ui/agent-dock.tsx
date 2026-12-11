import { messageFor, resolvePersonality } from "@minds/expression";
import { useMemo } from "react";
import { ViewBoundary } from "../../../components/view-boundary";
import { useExpressionStore } from "../model/expression.store";
import { useExpressionPreferences } from "../model/preferences.store";
import { useReducedMotion } from "../model/use-reduced-motion";
import { AgentCore } from "./agent-core";

/** Dock-sized Agent Core in the nav rail: what the open session's agent is doing. */
function Dock({ size }: { size: number }) {
	const active = useExpressionStore((s) => s.active);
	const enabled = useExpressionPreferences((s) => s.enabled);
	const level = useExpressionPreferences((s) => s.level);
	const personalityId = useExpressionPreferences((s) => s.personality);
	const reducedMotion = useReducedMotion();
	const personality = useMemo(() => resolvePersonality(personalityId), [personalityId]);
	const preferences = useMemo(
		() => ({ enabled, level, reducedMotion }),
		[enabled, level, reducedMotion],
	);
	const label = messageFor(active.expression, active.message, active.since);
	return (
		<span title={label}>
			<AgentCore
				active={active}
				personality={personality}
				preferences={preferences}
				surface="dock"
				size={size}
				label={`Agent：${label}`}
			/>
		</span>
	);
}

export function AgentDock({ size = 30 }: { size?: number }) {
	return (
		<ViewBoundary title="">
			<Dock size={size} />
		</ViewBoundary>
	);
}
