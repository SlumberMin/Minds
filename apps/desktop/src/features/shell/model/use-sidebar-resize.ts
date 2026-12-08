import { useCallback } from "react";
import { clampSidebarWidth, useShellStore } from "./shell-store";

/**
 * Drag the sidebar's right edge to resize it.
 *
 * The width is clamped to a range that keeps the transcript readable: below
 * 240 px the session titles truncate into nothing, above 320 px the sidebar
 * starts competing with the conversation for attention.
 */
export function useSidebarResize(): { onPointerDown: (event: React.PointerEvent) => void } {
	const setSidebarWidth = useShellStore((state) => state.setSidebarWidth);

	const onPointerDown = useCallback(
		(event: React.PointerEvent) => {
			const handle = event.currentTarget as HTMLElement;
			const startX = event.clientX;
			const startWidth = useShellStore.getState().sidebarWidth;
			handle.setPointerCapture(event.pointerId);

			const onMove = (move: PointerEvent): void => {
				setSidebarWidth(clampSidebarWidth(startWidth + (move.clientX - startX)));
			};
			const onUp = (): void => {
				handle.releasePointerCapture(event.pointerId);
				window.removeEventListener("pointermove", onMove);
				window.removeEventListener("pointerup", onUp);
			};

			window.addEventListener("pointermove", onMove);
			window.addEventListener("pointerup", onUp);
		},
		[setSidebarWidth],
	);

	return { onPointerDown };
}
