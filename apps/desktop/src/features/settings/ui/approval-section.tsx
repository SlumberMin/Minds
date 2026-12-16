import { configAgrees } from "../model/approval-model";
import { useApprovalStatus } from "../model/approval-policy-status";
import { useApprovalPolicyStore } from "../model/approval-policy-store";
import { ApprovalControls } from "./approval-section-controls";

export function ApprovalSection({ runtimeConfig }: { runtimeConfig: unknown }) {
	const saved = useApprovalPolicyStore((state) => state.policy.mode);
	const status = useApprovalStatus(saved);
	const different = typeof runtimeConfig === "string" && !configAgrees(saved, runtimeConfig);

	return (
		<section className="border-b border-border px-4 py-4">
			<h2 className="mb-2 text-sm font-semibold">AI 的操作权限</h2>
			<ApprovalControls key={status.id} status={status} />
			<p className="mt-2 max-w-2xl text-2xs leading-relaxed text-muted-foreground">
				{different && !status.loading && !status.problem && "AI 引擎的默认设置与这里不同。"}
				选择会应用到当前对话和新任务。这里的选择不会改动 AI 引擎的默认设置。
			</p>
		</section>
	);
}
