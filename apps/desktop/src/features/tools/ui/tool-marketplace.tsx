import { Button } from "@minds/ui";
import { useState } from "react";
import { toolCautions, toolCopy } from "../model/tool-display";
import { errorText, type ToolManifest, useToolsStore } from "../model/tools-store";
import { EmptyState, Page, PageHeader, TechnicalDetails } from "./kit";
import { groupPacks } from "./pack-management";
import { ToolRules } from "./tool-detail";

function PackRules({ name, tools }: { name: string; tools: ToolManifest[] }) {
	const { permissions, setToolPermission, isLoading, permissionError, error } = useToolsStore();
	const [busy, setBusy] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	const [review, setReview] = useState(false);
	const unset = tools.filter((tool) => !permissions.some((p) => p.toolId === tool.id));
	const blocked = permissionError !== null || error !== null || busy || isLoading;

	async function allow() {
		if (blocked || !review) return;
		setBusy(true);
		setFailure(null);
		try {
			for (const tool of unset) {
				await setToolPermission(tool.id, "allow");
				const state = useToolsStore.getState();
				if (
					state.error !== null ||
					state.permissionError !== null ||
					state.permissions.find((p) => p.toolId === tool.id)?.decision !== "allow"
				) {
					throw new Error("未能确认新规则。");
				}
			}
		} catch (err) {
			setFailure(errorText(err));
		} finally {
			setBusy(false);
			setReview(false);
		}
	}

	return (
		<details className="border-b pb-3 [overflow-wrap:anywhere]">
			<summary>
				{name}　{tools.length} 个工具
			</summary>
			<ul className="my-4 flex flex-col gap-4 pl-4">
				{tools.map((tool) => (
					<li key={tool.id} className="flex flex-col gap-1">
						<p>{toolCopy(tool).name}</p>
						<p className="text-xs text-muted-foreground">{toolCautions(tool)}</p>
						{!busy && <ToolRules tool={tool} />}
					</li>
				))}
			</ul>
			{busy ? (
				<p role="status">正在添加规则…</p>
			) : (
				!blocked &&
				unset.length > 0 &&
				(review ? (
					<div className="flex flex-col gap-3 text-xs">
						<p>以下工具可能无需再次询问就能运行，添加后无法在这里修改。请逐项确认。</p>
						<p>{unset.map((tool) => toolCopy(tool).name).join("、")}</p>
						<div className="flex flex-wrap gap-2">
							<Button onClick={() => setReview(false)}>取消</Button>
							<Button onClick={() => void allow()}>确认允许这 {unset.length} 个工具</Button>
						</div>
					</div>
				) : (
					<Button onClick={() => setReview(true)}>查看可批量允许的工具</Button>
				))
			)}
			{failure !== null && (
				<div role="alert" className="mt-2 text-xs">
					<p>部分规则可能已经保存，请刷新后逐项核对。</p>
					<TechnicalDetails label="错误详情" value={failure} />
				</div>
			)}
		</details>
	);
}

export function ToolMarketplace() {
	const { tools } = useToolsStore();
	if (!tools.length)
		return <EmptyState title="还没有工具" description="请先在「使用工具」中查找扩展工具。" />;
	return (
		<Page>
			<PageHeader
				title="设置工具权限"
				description="展开工具包，检查具体工具的权限和可能的影响。批量添加只针对未单独设置规则的工具。"
			/>
			{groupPacks(tools).map(([name, group]) => (
				<PackRules key={name} name={name} tools={group} />
			))}
		</Page>
	);
}
