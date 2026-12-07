import { cn } from "@minds/ui";
import type { ApprovalMode } from "../features/setup/model/wizard-state";

/**
 * Always-visible approval mode badge (design doc §12.1, risk R6).
 *
 * The point is that a user can never be unsure whether the agent is
 * auto-approving tool calls. Under `yolo` the badge takes the destructive
 * colour and says so in words — colour alone is not a sufficient signal.
 */
export function ApprovalBadge({ mode }: { mode: ApprovalMode }) {
	const yolo = mode === "yolo";
	const label = yolo ? "全部放行" : mode === "read-only" ? "只读" : "写操作需审批";

	return (
		<span
			title={
				yolo
					? "工具调用不再询问，会直接修改文件和执行命令"
					: mode === "read-only"
						? "任何写操作都会被拒绝"
						: "读取自由，写入前会询问"
			}
			className={cn(
				"rounded-md px-1.5 py-0.5 text-2xs",
				yolo
					? "border border-destructive text-destructive"
					: "border border-border text-muted-foreground",
			)}
		>
			{label}
		</span>
	);
}
