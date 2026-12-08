/**
 * What the connected AI engine says it can do.
 *
 * The descriptor arrives with the handle, so the UI gates on what the engine
 * actually reports instead of assuming. `null` means no engine has answered
 * yet; every entry stays available until one does, because hiding a control on
 * a guess is worse than showing one that turns out to work.
 */
import type { Capabilities } from "@minds/runtime-contract";
import { create } from "zustand";

export type Capability = keyof Capabilities;

interface CapabilityState {
	capabilities: Capabilities | null;
	setCapabilities: (capabilities: Capabilities | null) => void;
}

export const useCapabilityStore = create<CapabilityState>()((set) => ({
	capabilities: null,
	setCapabilities: (capabilities) => set({ capabilities }),
}));

const REASON: Record<Capability, string> = {
	streaming: "当前 AI 引擎不支持流式输出",
	toolCalls: "当前 AI 引擎不会报告工具调用",
	interrupt: "当前 AI 引擎不支持中止",
	uiRequests: "当前 AI 引擎不会发起需要你处理的请求",
	approvals: "当前 AI 引擎不会发起审批",
	sessionList: "当前 AI 引擎不提供对话列表",
	subagents: "当前 AI 引擎不会运行子代理",
	modelSwitch: "当前 AI 引擎不支持切换模型",
};

export interface CapabilityGate {
	enabled: boolean;
	/** Why the entry is unavailable, for a tooltip or an inline note. */
	reason: string | null;
}

export function gateOf(capabilities: Capabilities | null, capability: Capability): CapabilityGate {
	if (capabilities === null || capabilities[capability]) return { enabled: true, reason: null };
	return { enabled: false, reason: REASON[capability] };
}

export function useCapability(capability: Capability): CapabilityGate {
	const capabilities = useCapabilityStore((state) => state.capabilities);
	return gateOf(capabilities, capability);
}
