import { cn } from "@minds/ui";
import { Check, ChevronDown, Hand, ShieldAlert, ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { useApprovalPolicyStore } from "../features/settings/model/approval-policy-store";
import type { ApprovalMode } from "../features/setup/model/wizard-state";

/**
 * Approval mode, always visible and switchable from the conversation
 * (design doc §12.1, risk R6). The host judges every answer against this
 * policy, so a change applies to the next approval at once; whether the
 * engine asks at all (全部放行 vs the rest) follows on the next session.
 */
const MODES: readonly {
	value: ApprovalMode;
	label: string;
	hint: string;
	icon: typeof Hand;
}[] = [
	{ value: "read-only", label: "只读", hint: "任何写操作都会被拒绝", icon: ShieldCheck },
	{
		value: "ask-before-write",
		label: "写操作需审批",
		hint: "读取自由，写入和执行命令前先问你",
		icon: Hand,
	},
	{
		value: "yolo",
		label: "完全访问",
		hint: "不再询问，可直接修改文件和执行命令（新会话生效）",
		icon: ShieldAlert,
	},
];

export function ApprovalBadge({ mode }: { mode: ApprovalMode }) {
	const setMode = useApprovalPolicyStore((state) => state.setMode);
	const [open, setOpen] = useState(false);
	const current = MODES.find((entry) => entry.value === mode) ?? MODES[1];
	const yolo = mode === "yolo";

	useEffect(() => {
		if (!open) return;
		const onKey = (event: KeyboardEvent) => {
			if (event.key === "Escape") setOpen(false);
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [open]);

	if (!current) return null;
	const Icon = current.icon;
	return (
		<div className="workbench-approval relative shrink-0">
			<button
				type="button"
				aria-haspopup="menu"
				aria-label={current.label}
				aria-expanded={open}
				title={current.hint}
				onClick={() => setOpen((value) => !value)}
				className={cn(
					"minds-pressable inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-2xs",
					yolo
						? "border border-destructive text-destructive hover:bg-destructive/10"
						: "border border-border text-muted-foreground hover:bg-accent hover:text-foreground",
				)}
			>
				<Icon size={12} aria-hidden="true" />
				<span>{current.label}</span>
				<ChevronDown size={11} aria-hidden="true" />
			</button>
			{open && (
				<>
					<div className="fixed inset-0 z-40" aria-hidden="true" onClick={() => setOpen(false)} />
					<div
						role="menu"
						className="minds-popover-in glass-modal absolute top-full right-0 z-50 mt-1 w-72 rounded-xl border border-border p-1"
					>
						{MODES.map((entry) => {
							const EntryIcon = entry.icon;
							const danger = entry.value === "yolo";
							return (
								<button
									key={entry.value}
									type="button"
									role="menuitemradio"
									aria-checked={entry.value === mode}
									className="minds-menu-item flex w-full items-start gap-2 rounded-lg px-2.5 py-2 text-left hover:bg-accent focus-visible:bg-accent focus-visible:outline-none"
									onClick={() => {
										setMode(entry.value);
										setOpen(false);
									}}
								>
									<EntryIcon
										size={14}
										aria-hidden="true"
										className={cn("mt-0.5 shrink-0", danger && "text-destructive")}
									/>
									<span className="min-w-0 flex-1">
										<span className={cn("block text-xs font-medium", danger && "text-destructive")}>
											{entry.label}
										</span>
										<span className="block text-2xs text-muted-foreground">{entry.hint}</span>
									</span>
									{entry.value === mode && (
										<Check size={14} aria-hidden="true" className="mt-0.5 shrink-0" />
									)}
								</button>
							);
						})}
					</div>
				</>
			)}
		</div>
	);
}
