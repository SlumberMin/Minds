import { Button } from "@minds/ui";
import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { packName, toolCautions, toolCopy } from "../model/tool-display";
import {
	errorText,
	type ToolManifest,
	type ToolPermission,
	useToolsStore,
} from "../model/tools-store";
import { ToolOutput } from "./artifact-viewer";
import { formatMs, KeyValue, Page, PageHeader, TechnicalDetails } from "./kit";
import { ToolForm } from "./tool-form";

const DECISIONS: Record<ToolPermission["decision"], string> = {
	ask: "先询问",
	deny: "拒绝",
	allow: "允许",
};

export function ToolRules({ tool }: { tool: ToolManifest }) {
	const { permissions, permissionError, setToolPermission, isLoading, error } = useToolsStore();
	const current = permissions.find((p) => p.toolId === tool.id);
	const [pending, setPending] = useState<ToolPermission["decision"] | null>(null);
	const [saving, setSaving] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);

	async function save() {
		if (!pending || saving || current) return;
		setSaving(true);
		setFailure(null);
		try {
			await setToolPermission(tool.id, pending);
			setPending(null);
		} catch (cause) {
			setFailure(errorText(cause));
		} finally {
			setSaving(false);
		}
	}

	return (
		<details className="text-xs">
			<summary className="font-medium">
				工具权限　
				{permissionError !== null || error !== null
					? "读取失败"
					: current
						? DECISIONS[current.decision]
						: "未单独设置"}
			</summary>
			<div className="mt-3 flex flex-col items-start gap-3">
				<p className="text-muted-foreground">
					单独设置的规则也会影响 AI 使用这个工具。是否能运行还取决于其他权限限制。
				</p>
				{permissionError !== null || error !== null ? (
					<>
						<p role="alert">暂时无法确认权限，请刷新工具箱。</p>
						<TechnicalDetails label="错误详情" value={permissionError ?? error} />
					</>
				) : current ? (
					<p>已有单独规则。当前版本暂不支持在此替换或删除规则。</p>
				) : (
					<>
						<p>添加后暂时无法在这里修改。选择「先询问」后，请在对话中发起需要确认的操作。</p>
						<fieldset disabled={saving || isLoading} className="flex flex-wrap gap-3">
							<legend className="sr-only">添加工具权限规则</legend>
							{(["ask", "deny", "allow"] as const).map((decision) => (
								<label key={decision} className="flex items-center gap-1">
									<input
										type="radio"
										name={tool.id}
										checked={pending === decision}
										onChange={() => setPending(decision)}
									/>
									{DECISIONS[decision]}
								</label>
							))}
						</fieldset>
						{pending === "allow" && (
							<p>允许后，这个工具可能无需再次询问就能运行。请先核对它的用途和权限。</p>
						)}
						<Button disabled={saving || isLoading || !pending} onClick={() => void save()}>
							{saving ? "正在保存…" : "添加规则"}
						</Button>
					</>
				)}
				{failure !== null && (
					<div role="alert">
						<p>未能确认规则是否保存，请刷新后检查。</p>
						<TechnicalDetails label="错误详情" value={failure} />
					</div>
				)}
			</div>
		</details>
	);
}

function StartHere({ tools }: { tools: ToolManifest[] }) {
	const selectTool = useToolsStore((s) => s.selectTool);
	const common = ["find_files", "file_info", "web_fetch", "image_info"]
		.map((id) => tools.find((tool) => tool.id === id && tool.executor.type === "native"))
		.filter((tool) => tool !== undefined);
	return (
		<Page>
			<PageHeader
				title="你想做什么？"
				description="从列表中选择工具，查看要填写的内容和可能的影响。只有点击「运行工具」才会执行。"
			/>
			{common.length > 0 && (
				<div>
					<h3 className="mb-2 text-xs font-medium text-muted-foreground">常用操作</h3>
					{common.map((tool) => {
						const { name, description } = toolCopy(tool);
						return (
							<button
								key={tool.id}
								type="button"
								className="tools-option"
								onClick={() => selectTool(tool.id)}
							>
								<span className="flex items-center justify-between font-medium">
									{name}
									<ChevronRight size={14} strokeWidth={1.5} aria-hidden="true" />
								</span>
								<span className="text-xs text-muted-foreground">{description}</span>
							</button>
						);
					})}
				</div>
			)}
			<div className="flex flex-col gap-2 text-xs text-muted-foreground">
				<p>要让 AI 帮你操作，也可以直接在对话里描述需求。需要确认时，请在对话里处理。</p>
				<p>「使用记录」可查最近运行过哪些工具。添加了工具扩展后，点「查找扩展工具」更新列表。</p>
			</div>
		</Page>
	);
}

export function ToolDetail() {
	const { selectedToolId, tools, executionError, resultToolId, lastResult, selectTool } =
		useToolsStore();
	const tool = tools.find((item) => item.id === selectedToolId);
	if (!tool) return <StartHere tools={tools} />;
	const { name, description, unavailable } = toolCopy(tool);
	const cautions = toolCautions(tool);
	return (
		<Page>
			<PageHeader
				title={name}
				description={description || "工具没有提供用途说明。请确认来源后再运行。"}
				actions={
					<Button size="sm" variant="ghost" onClick={() => selectTool(null)}>
						返回指南
					</Button>
				}
			/>
			<div className="flex flex-col gap-1 text-xs text-muted-foreground [overflow-wrap:anywhere]">
				<p>
					{packName(tool)}
					{tool.annotations.readOnlyHint && !tool.annotations.destructiveHint
						? "　工具声明为只读"
						: ""}
				</p>
				{cautions && <p className="text-foreground">{cautions}。</p>}
				<p>手动运行会实际执行操作。需要确认的操作，请在对话中发起。</p>
			</div>
			{unavailable ? (
				<p role="status">暂不可用，当前版本只能返回示例数据。</p>
			) : (
				<ToolForm key={tool.id} tool={tool} />
			)}
			{resultToolId === tool.id && executionError !== null && (
				<div role="alert" className="flex flex-col gap-2 text-xs">
					<p className="text-destructive">
						未能获取运行结果。请检查输入并在「使用记录」中核对执行情况。
					</p>
					<TechnicalDetails label="错误详情" value={executionError} />
				</div>
			)}
			{resultToolId === tool.id && lastResult && <ToolOutput result={lastResult} />}
			<div className="flex flex-col gap-4 border-t pt-4">
				<ToolRules key={tool.id} tool={tool} />
				<details className="text-xs">
					<summary className="font-medium">技术详情</summary>
					<div className="mt-3 flex flex-col gap-3">
						<KeyValue
							items={[
								{ label: "工具标识", value: tool.id },
								{ label: "原名", value: tool.name || "未提供" },
								{ label: "版本", value: tool.version || "未知" },
								{
									label: "平台",
									value:
										tool.platform.map((p) => (p === "mac-o-s" ? "macOS" : p)).join("、") ||
										"未指定",
								},
								{ label: "超时时间", value: formatMs(tool.execution.timeoutMs) },
								{
									label: "输出上限",
									value: `${tool.execution.maxOutputBytes.toLocaleString()} 字节`,
								},
							]}
						/>
						<TechnicalDetails label="输入格式" value={tool.inputSchema} />
						<TechnicalDetails label="完整工具说明" value={tool} />
					</div>
				</details>
			</div>
		</Page>
	);
}
