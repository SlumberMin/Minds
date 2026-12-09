import { Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { isTauriHost, type WindowControl, windowControl } from "../bridge";

/**
 * Caption buttons for the self-drawn title area (issue #9).
 *
 * The window has no system frame, so minimize / maximize / close live here.
 * The maximize button carries the id the snap-layout overlay targets, which is
 * what keeps the Win11 Snap Layout flyout on hover. Drag, double-click to
 * maximize and the system menu come from `data-tauri-drag-region` on the bar.
 */
const BUTTONS: readonly { action: WindowControl; label: string; id?: string }[] = [
	{ action: "minimize", label: "最小化" },
	{ action: "toggle-maximize", label: "最大化或还原", id: "window-maximize" },
	{ action: "close", label: "关闭" },
];

function Icon({ action }: { action: WindowControl }) {
	if (action === "minimize") return <Minus size={14} strokeWidth={1.5} aria-hidden="true" />;
	if (action === "close") return <X size={14} strokeWidth={1.5} aria-hidden="true" />;
	return <Square size={11} strokeWidth={1.5} aria-hidden="true" />;
}

interface SnapLayoutGlobal {
	snapLayout?: { changePadding: (options: Record<string, number>) => void };
}

/**
 * Keeps the native Snap hit area on top of the maximize button.
 *
 * The plugin places an invisible native window over the button and only
 * re-measures when the button or the body resizes. When something else in the
 * header changes width (title, folder name, permission badge, pending count)
 * the button moves without resizing, the hit area stays behind and lands on
 * the permission badge: hovering it opens Snap, clicking it maximizes.
 * Watching the whole header and asking for a re-measure closes that gap.
 */
function useSnapBoundsFollowHeader(caption: HTMLDivElement | null): void {
	useEffect(() => {
		const header = caption?.closest("header");
		if (!header) return;
		const resync = (): void => {
			(window as unknown as SnapLayoutGlobal).snapLayout?.changePadding({});
		};
		const sizes = new ResizeObserver(resync);
		const observeAll = (): void => {
			sizes.disconnect();
			sizes.observe(header);
			for (const element of header.querySelectorAll("*")) sizes.observe(element);
		};
		observeAll();
		const tree = new MutationObserver(() => {
			observeAll();
			resync();
		});
		tree.observe(header, { childList: true, subtree: true, characterData: true });
		void document.fonts?.ready.then(resync);
		return () => {
			sizes.disconnect();
			tree.disconnect();
		};
	}, [caption]);
}

export function WindowControls() {
	const [caption, setCaption] = useState<HTMLDivElement | null>(null);
	useSnapBoundsFollowHeader(caption);
	if (!isTauriHost) return null;
	return (
		<div ref={setCaption} className="workbench-caption">
			{BUTTONS.map((button) => (
				<button
					key={button.action}
					id={button.id}
					type="button"
					aria-label={button.label}
					title={button.label}
					className={
						button.action === "close"
							? "workbench-caption-button workbench-caption-close"
							: "workbench-caption-button"
					}
					onClick={() => void windowControl(button.action)}
				>
					<Icon action={button.action} />
				</button>
			))}
		</div>
	);
}
