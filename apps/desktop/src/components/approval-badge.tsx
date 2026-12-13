import { cn } from "@minds/ui";
import { ChevronDown, Clock, ShieldQuestion } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import type { PolicyMode } from "../bridge/approval";
import { useApprovalStatus } from "../features/settings/model/approval-policy-status";
import { ApprovalControls, MODE_ICON } from "../features/settings/ui/approval-section-controls";

export function ApprovalBadge({ mode }: { mode: PolicyMode }) {
	const status = useApprovalStatus(mode);
	const [open, setOpen] = useState(false);
	const container = useRef<HTMLDivElement>(null);
	const trigger = useRef<HTMLButtonElement>(null);
	const popover = useRef<HTMLDivElement>(null);
	const panelId = useId();
	const danger = status.active === "yolo";
	const Icon = status.active ? MODE_ICON[status.active] : ShieldQuestion;

	useEffect(() => {
		if (!open) return;
		popover.current?.focus();
		const dismissOutside = (event: Event) => {
			if (event.target instanceof Node && !container.current?.contains(event.target))
				setOpen(false);
		};
		const onKey = (event: KeyboardEvent) => {
			if (event.key !== "Escape" || event.isComposing) return;
			event.preventDefault();
			event.stopPropagation();
			setOpen(false);
			trigger.current?.focus();
		};
		window.addEventListener("keydown", onKey, true);
		document.addEventListener("pointerdown", dismissOutside);
		document.addEventListener("focusin", dismissOutside);
		return () => {
			window.removeEventListener("keydown", onKey, true);
			document.removeEventListener("pointerdown", dismissOutside);
			document.removeEventListener("focusin", dismissOutside);
		};
	}, [open]);

	return (
		<div ref={container} className="workbench-approval relative shrink-0">
			<button
				ref={trigger}
				type="button"
				aria-haspopup="dialog"
				aria-label={`操作权限，${status.label}`}
				aria-expanded={open}
				aria-controls={open ? panelId : undefined}
				title={status.detail}
				onClick={() => setOpen((value) => !value)}
				className={cn(
					"minds-pressable inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-2xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
					danger || status.problem
						? "border-destructive text-destructive hover:bg-destructive/10"
						: "border-border text-muted-foreground hover:bg-accent hover:text-foreground",
				)}
			>
				<Icon size={14} strokeWidth={1.5} aria-hidden="true" />
				<span>{status.label}</span>
				{status.pending ? (
					<Clock size={14} strokeWidth={1.5} aria-hidden="true" />
				) : (
					<ChevronDown size={14} strokeWidth={1.5} aria-hidden="true" />
				)}
			</button>
			{open && (
				<div
					id={panelId}
					ref={popover}
					role="dialog"
					aria-label="AI 的操作权限"
					tabIndex={-1}
					className="minds-popover-in glass-float absolute top-full right-0 z-50 mt-2 max-h-[80vh] w-72 overflow-y-auto rounded-xl border border-border p-3 outline-none"
				>
					<ApprovalControls key={status.id} status={status} onStarted={() => setOpen(false)} />
				</div>
			)}
		</div>
	);
}
