import type { UiAnswer } from "@minds/runtime-contract";
import { useEffect, useRef, useState } from "react";
import { useShellStore } from "../../shell/model/shell-store";
import { useConversationStore } from "../model/conversation-store";
import { isTyping, needsModal } from "../model/request-modal-policy";
import { InteractionCard } from "./interaction-card";

const FOCUSABLE =
	'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

/**
 * The modal half of the pending queue.
 *
 * Requests that need focus and privacy open here; everything else stays in the
 * side panel. One modal at a time, focus trapped inside it, Escape closes it and
 * gives the keyboard back to whatever had it.
 */
export function RequestModalHost() {
	const pending = useConversationStore((state) => state.pendingRequests);
	const answer = useConversationStore((state) => state.answer);
	const modalRequestId = useShellStore((state) => state.modalRequestId);
	const setModalRequestId = useShellStore((state) => state.setModalRequestId);
	const [submitted, setSubmitted] = useState(false);
	const dialogRef = useRef<HTMLDivElement | null>(null);
	const restoreFocus = useRef<HTMLElement | null>(null);

	const request =
		pending.find((entry) => entry.requestId === modalRequestId && needsModal(entry)) ?? null;
	const headId = pending[0]?.requestId ?? null;

	// A new blocking request that needs focus opens by itself — but never while
	// the user is typing, because taking the keyboard mid-sentence loses work.
	useEffect(() => {
		if (!headId) return;
		const head = useConversationStore.getState().pendingRequests[0];
		if (!head || !needsModal(head)) return;
		if (isTyping(document.activeElement)) return;
		useShellStore.getState().setModalRequestId(head.requestId);
	}, [headId]);

	useEffect(() => {
		if (request) setSubmitted(false);
	}, [request]);

	// A receipt, then the modal closes on its own: the answer is already gone
	// from the queue, so leaving an empty dialog up would only confuse.
	useEffect(() => {
		if (!submitted) return;
		const timer = window.setTimeout(() => {
			setSubmitted(false);
			useShellStore.getState().setModalRequestId(null);
		}, 1200);
		return () => window.clearTimeout(timer);
	}, [submitted]);

	// Focus moves into the dialog when it opens, and comes back when it closes.
	useEffect(() => {
		if (!request) return;
		restoreFocus.current = document.activeElement as HTMLElement | null;
		const frame = requestAnimationFrame(() => {
			const first = dialogRef.current?.querySelector<HTMLElement>(FOCUSABLE);
			(first ?? dialogRef.current)?.focus();
		});
		return () => {
			cancelAnimationFrame(frame);
			restoreFocus.current?.focus();
		};
	}, [request]);

	if (!request && !submitted) return null;

	const close = (): void => {
		setSubmitted(false);
		setModalRequestId(null);
	};

	const submit = async (value: UiAnswer): Promise<void> => {
		await answer(value);
		if (answer === useConversationStore.getState().answer) setSubmitted(true);
	};

	const onKeyDown = (event: React.KeyboardEvent): void => {
		if (event.key === "Escape") {
			event.preventDefault();
			// The shell's own Escape handler aborts a running turn; inside this
			// dialog Escape means "close the dialog" and nothing else.
			event.stopPropagation();
			close();
			return;
		}
		if (event.key !== "Tab") return;
		const focusables = dialogRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE);
		if (!focusables || focusables.length === 0) return;
		const first = focusables[0];
		const last = focusables[focusables.length - 1];
		if (first === undefined || last === undefined) return;
		if (event.shiftKey && document.activeElement === first) {
			event.preventDefault();
			last.focus();
		} else if (!event.shiftKey && document.activeElement === last) {
			event.preventDefault();
			first.focus();
		}
	};

	return (
		<div className="minds-scrim fixed inset-0 z-50 flex items-center justify-center bg-foreground/20 p-6">
			<button
				type="button"
				aria-label="关闭"
				tabIndex={-1}
				className="absolute inset-0 cursor-default"
				onClick={close}
			/>
			<div
				ref={dialogRef}
				role="dialog"
				aria-modal="true"
				aria-label="需要你处理"
				tabIndex={-1}
				className="minds-modal-in glass-modal relative w-full max-w-lg rounded-xl border border-border p-4 outline-none"
				onKeyDown={onKeyDown}
			>
				{request ? (
					<InteractionCard key={request.requestId} request={request} onAnswer={submit} />
				) : (
					<p role="status" className="py-6 text-center text-sm">
						已提交。
					</p>
				)}
				{request && (
					<div className="mt-2 flex justify-end">
						<button
							type="button"
							className="minds-pressable rounded-md px-2 py-1 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={close}
						>
							稍后处理
						</button>
					</div>
				)}
			</div>
		</div>
	);
}
