import { useEffect } from "react";
import { configAgrees, describeApproval, warningFor } from "../model/approval-model";
import { useApprovalPolicyStore } from "../model/approval-policy-store";

/**
 * What the approval mode does, and how it relates to the runtime's own config.
 *
 * The two are separate facts: Minds passes `--approval-mode` per process and
 * never writes `config.yml`, so the config value shown here is *not* what this
 * app uses. Saying that plainly is the point of the panel — otherwise someone
 * who reads `omp config get tools.approvalMode` would draw the wrong
 * conclusion about what will happen when a tool wants to write.
 */
export function ApprovalSection({ runtimeConfig }: { runtimeConfig: unknown }) {
	const mode = useApprovalPolicyStore((state) => state.policy.mode);
	const ensureLoaded = useApprovalPolicyStore((state) => state.ensureLoaded);
	const described = describeApproval(mode);
	const warning = warningFor(mode);
	const config = typeof runtimeConfig === "string" ? runtimeConfig : null;
	const agrees = configAgrees(mode, config);

	useEffect(() => {
		void ensureLoaded();
	}, [ensureLoaded]);

	return (
		<section className="border-b border-border px-4 py-4">
			<h2 className="mb-2 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				AI 的操作权限
			</h2>
			<div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
				<span className="text-sm">{described.label}</span>
				<span className="font-mono text-2xs text-muted-foreground">
					--approval-mode {described.runtimeMode}
				</span>
			</div>
			<p className="mt-1 max-w-2xl text-2xs leading-relaxed text-muted-foreground">
				{described.summary}
			</p>
			{warning && (
				<p className="mt-1.5 text-2xs text-foreground" role="note">
					{warning}
				</p>
			)}
			<p className="mt-1.5 text-2xs text-muted-foreground">
				{agrees
					? "AI 引擎自己的配置与这里一致。"
					: `AI 引擎自己的配置是 ${config ?? "未设置"}，但 Minds 启动时总会显式把上面的选择传给 AI 引擎，所以生效的是这里的选择。`}
			</p>
			<p className="mt-1 text-2xs text-muted-foreground">
				要修改，重新运行首次设置向导；Minds 不会在后台改动 AI 引擎的配置。
			</p>
		</section>
	);
}
