/**
 * Branch navigation for the conversation tree.
 *
 * Messages form a tree via `parentId`. The timeline follows the "head" branch
 * by default; these helpers let the user navigate to alternative versions.
 */
import type { ConversationMessage, ConversationState } from "./conversation-state";

/**
 * Get messages visible on the active branch.
 *
 * Follows `branchOverrides` to select the head of each branch. Messages that
 * have been superseded by a branch are excluded. Returns messages in `seq` order.
 */
export function visibleMessages(state: ConversationState): ConversationMessage[] {
	const overridden = new Set<string>();
	for (const [replaced, replacement] of state.branchOverrides) {
		if (replaced !== replacement) {
			overridden.add(replaced);
		}
	}
	return state.messages
		.filter((message) => !overridden.has(message.id))
		.sort((a, b) => a.seq - b.seq);
}

/**
 * Find all children of a message (messages with this parentId).
 *
 * Used by the BranchPicker to show alternative versions of a message.
 */
export function messageChildren(
	messages: ConversationMessage[],
	parentId: string,
): ConversationMessage[] {
	return messages.filter((message) => message.parentId === parentId).sort((a, b) => a.seq - b.seq);
}

/**
 * Switch to a different branch at the given message.
 *
 * Sets `branchOverrides[messageId] = newMessageId`, which causes `visibleMessages`
 * to exclude the old message and include the new one. Returns updated state.
 */
export function switchBranch(
	state: ConversationState,
	originalMessageId: string,
	newMessageId: string,
): ConversationState {
	const branchOverrides = new Map(state.branchOverrides);
	branchOverrides.set(originalMessageId, newMessageId);
	return { ...state, branchOverrides };
}
