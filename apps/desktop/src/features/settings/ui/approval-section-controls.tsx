import { Button, cn } from "@minds/ui";
import { Check, Hand, ShieldAlert, ShieldCheck } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { PolicyMode } from "../../../bridge/approval";
import { requiresExtraConfirmation } from "../../setup/model/wizard-state";
import { type ApprovalStatus, MODE_HINT, MODE_LABEL } from "../model/approval-policy-status";

export const MODE_ICON = {
	"read-only": ShieldCheck,
	"ask-before-write": Hand,
	yolo: ShieldAlert,
} satisfies Record<PolicyMode, typeof Hand>;

const MODES: readonly PolicyMode[] = ["read-only", "ask-before-write", "yolo"];

export function ApprovalControls({
	status,
	onStarted,
}: {
	status: ApprovalStatus;
	onStarted?: () => void;
}) {
	const { active, saved, pending, saving, loading, problem, waiting } = status;
	const [confirm, setConfirm] = useState(false);
	const confirmation = useRef<HTMLFieldSetElement>(null);
	const full = useRef<HTMLButtonElement>(null);

	useEffect(() => {
		if (confirm) confirmation.current?.querySelector("button")?.focus();
	}, [confirm]);

	function choose(mode: PolicyMode) {
		if (saving || loading || problem) return;
		if (mode === saved) {
			setConfirm(false);
			return;
		}
		if (requiresExtraConfirmation(mode)) {
			setConfirm(true);
			return;
		}
		setConfirm(false);
		void status.setMode(mode);
	}

	const busy = saving || loading;
	return (
		<div className="max-w-2xl space-y-2 text-left text-xs leading-relaxed">
			<p
				role={problem ? "alert" : "status"}
				className={cn(
					"text-muted-foreground",
					(problem || active === "yolo") && "text-destructive",
				)}
			>
				{status.detail}
			</p>
			{problem ? (
				<Button size="sm" onClick={status.retry}>
					重新读取
				</Button>
			) : (
				<>
					<fieldset aria-label="选择操作权限">
						{MODES.map((mode) => {
							const Icon = MODE_ICON[mode];
							const selected = saved === mode && !loading;
							return (
								<button
									key={mode}
									type="button"
									ref={mode === "yolo" ? full : undefined}
									aria-label={MODE_LABEL[mode]}
									aria-pressed={selected}
									disabled={busy}
									onClick={() => choose(mode)}
									className="minds-menu-item flex w-full items-start gap-2 rounded-lg px-2 py-2 text-left hover:bg-accent active:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-50"
								>
									<Icon
										size={14}
										strokeWidth={1.5}
										aria-hidden="true"
										className={cn("mt-0.5 shrink-0", mode === "yolo" && "text-destructive")}
									/>
									<span className="min-w-0 flex-1">
										<span className="font-medium">{MODE_LABEL[mode]}</span>
										{pending && (selected || mode === active) && (
											<span className="ml-2 text-2xs text-muted-foreground">
												{selected ? "新任务生效" : "当前对话"}
											</span>
										)}
										<span className="block text-2xs text-muted-foreground">{MODE_HINT[mode]}</span>
									</span>
									{selected && (
										<Check
											size={14}
											strokeWidth={1.5}
											aria-hidden="true"
											className="mt-0.5 shrink-0"
										/>
									)}
								</button>
							);
						})}
					</fieldset>
					{confirm && !busy && (
						<fieldset ref={confirmation} aria-label="确认开启完全访问" className="space-y-2">
							<p>新任务可以直接修改或删除文件、执行命令。请只在信任的项目中开启。</p>
							<div className="flex flex-wrap justify-end gap-2">
								<Button
									onClick={() => {
										setConfirm(false);
										full.current?.focus();
									}}
								>
									取消
								</Button>
								<Button
									variant="danger"
									onClick={() => {
										setConfirm(false);
										void status.setMode("yolo");
									}}
								>
									确认开启完全访问
								</Button>
							</div>
						</fieldset>
					)}
					<p className="text-2xs text-muted-foreground">
						完全访问下，访问受限文件夹、截屏和有单独规则的工具仍可能需要确认。
						{waiting && "已有请求仍需你处理。"}
					</p>
					{pending && !confirm && !busy && (
						<div className="flex flex-wrap items-center justify-end gap-2">
							{!status.canStart && (
								<span className="mr-auto text-2xs text-muted-foreground">
									当前任务结束后即可新建。
								</span>
							)}
							<Button
								variant="primary"
								disabled={!status.canStart}
								onClick={async () => {
									if (await status.start()) onStarted?.();
								}}
							>
								新建任务并应用
							</Button>
							{status.startFailed && (
								<p role="alert" className="text-destructive">
									未能新建任务，请从侧栏重试。
								</p>
							)}
						</div>
					)}
				</>
			)}
		</div>
	);
}
