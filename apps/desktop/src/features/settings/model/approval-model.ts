/**
 * Explaining what the approval mode actually does.
 *
 * There are three different things in play and they are easy to conflate:
 *
 * 1. what the user picked in Minds' wizard (a product-level choice);
 * 2. what that becomes on the runtime's command line (`--approval-mode`);
 * 3. what the runtime's own config would have done if Minds had not passed
 *    anything — and OMP's default auto-approves writes.
 *
 * The panel exists so the user can see all three, because "the app said ask
 * before writing" and "the runtime asks before writing" are only the same thing
 * while the mapping below holds.
 */
import type { ApprovalMode } from "../../setup/model/wizard-state";

export interface ApprovalDescription {
	/** What the user selected, in their words. */
	label: string;
	/** What it means for a tool call, one line. */
	summary: string;
	/** The `--approval-mode` value Minds passes. */
	runtimeMode: string;
	/** Whether a write needs a click before it happens. */
	asksBeforeWrite: boolean;
	/** Whether the runtime's own default would have looked the same. */
	sameAsRuntimeDefault: boolean;
}

/**
 * OMP's default when `--approval-mode` is absent.
 *
 * Verified by running a write tool without the flag and receiving no approval
 * frame, which is why `OmpLaunch` always states a mode explicitly.
 */
export const RUNTIME_DEFAULT_MODE = "yolo";

/** Every Minds choice, described. */
const DESCRIPTIONS: Record<ApprovalMode, Omit<ApprovalDescription, "sameAsRuntimeDefault">> = {
	"read-only": {
		label: "只读",
		summary: "读取随意放行；写入被拒绝，工具会报告失败而不是等你点确认。",
		runtimeMode: "always-ask",
		asksBeforeWrite: true,
	},
	"ask-before-write": {
		label: "写操作需审批",
		summary: "读取随意放行；每次写入、执行命令前都会出现确认卡片。",
		runtimeMode: "always-ask",
		asksBeforeWrite: true,
	},
	yolo: {
		label: "全部放行",
		summary: "任何工具调用都不再询问。适合可信仓库，不适合别人的代码。",
		runtimeMode: "yolo",
		asksBeforeWrite: false,
	},
};

/** Describe a Minds approval choice, including how it maps to the runtime. */
export function describeApproval(mode: ApprovalMode): ApprovalDescription {
	const base = DESCRIPTIONS[mode];
	return {
		...base,
		sameAsRuntimeDefault: base.runtimeMode === RUNTIME_DEFAULT_MODE,
	};
}

/**
 * A warning for a choice that reduces protection.
 *
 * Only `yolo` does, and only because the runtime default would have done the
 * same thing — the point is to say "this is not the safe default" rather than
 * to re-ask for confirmation the user already gave.
 */
export function warningFor(mode: ApprovalMode): string | null {
	return mode === "yolo" ? "这与 OMP 的默认行为相同：任何工具调用都不会询问。" : null;
}

/**
 * Whether Minds' choice differs from what the runtime's config says.
 *
 * The runtime config is a separate fact (`tools.approvalMode`) and Minds does
 * not write it. When they disagree the panel says so, because a user reading
 * `omp config` would otherwise see a value that has no effect on this app.
 */
export function configAgrees(userChosen: ApprovalMode, runtimeConfig: string | null): boolean {
	if (runtimeConfig === null) return false;
	return DESCRIPTIONS[userChosen].runtimeMode === runtimeConfig;
}
