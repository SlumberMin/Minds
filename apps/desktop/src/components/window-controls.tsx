import { Minus, Square, X } from "lucide-react";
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

export function WindowControls() {
	if (!isTauriHost) return null;
	return (
		<div className="workbench-caption">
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
