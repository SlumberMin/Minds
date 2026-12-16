import { create } from "zustand";
import type { PolicyMode } from "../../../bridge/approval";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { sessionIdle } from "../../conversation/model/session-idle";
import { useApprovalPolicyStore } from "./approval-policy-store";

type Owner = ReturnType<typeof useConversationStore.getState>["retry"];
interface Change {
	owner: Owner | null;
	mode: PolicyMode | null;
}

const empty: Change = { owner: null, mode: null };
export const usePermissionChange = create<Change>(() => empty);
let cancel: (() => void) | undefined;

// The user's choice belongs to this connection only. Navigating to another
// view must not cancel it, and returning to the same id must not inherit it.
export async function changeMode(mode: PolicyMode, active: PolicyMode | null) {
	const policy = useApprovalPolicyStore.getState();
	if (!policy.loaded || policy.error || policy.saving) return;
	const { retry: owner, sessionId } = useConversationStore.getState();
	const reconnect =
		policy.hosted && !!sessionId && active !== null && (mode === "yolo") !== (active === "yolo");
	cancel?.();
	const request = { owner, mode };
	if (reconnect) usePermissionChange.setState(request, true);
	if (policy.policy.mode !== mode) await policy.setMode(mode);
	if (!reconnect || usePermissionChange.getState() !== request) return;

	const clear = () => {
		unsubscribe();
		if (cancel === clear) cancel = undefined;
		if (usePermissionChange.getState() === request) usePermissionChange.setState(empty, true);
	};
	const check = () => {
		if (usePermissionChange.getState() !== request) return;
		const live = useConversationStore.getState();
		const saved = useApprovalPolicyStore.getState();
		if (
			live.retry !== owner ||
			live.sessionId !== sessionId ||
			live.phase === "failed" ||
			saved.error ||
			!saved.hosted ||
			saved.policy.mode !== mode
		) {
			clear();
			return;
		}
		if (!sessionIdle(live)) return;
		unsubscribe();
		live.reconnect();
		clear();
	};
	// Keep waiting even if the popover, settings or workbench unmounts.
	const unsubscribe = useConversationStore.subscribe(() => queueMicrotask(check));
	cancel = clear;
	check();
}
