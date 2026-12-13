import { packName, toolCautions, toolCopy } from "../model/tool-display";
import { useToolsStore } from "../model/tools-store";
import { EmptyState, Page, PageHeader, TechnicalDetails } from "./kit";

export function SecurityAudit() {
	const tools = useToolsStore((s) => s.tools);
	if (!tools.length)
		return <EmptyState title="还没有工具" description="请先在「使用工具」中查找扩展工具。" />;
	const flagged = tools.filter((tool) => toolCautions(tool));
	return (
		<Page>
			<PageHeader
				title="查看敏感操作"
				description="这里只列出工具自己声明的能力。运行前请确认工具来源、操作对象和可能的影响。"
			/>
			{flagged.length === 0 ? (
				<p>当前工具均未声明下列敏感操作。未声明的工具仍可能有风险。</p>
			) : (
				<section>
					<h3 className="pb-1 text-xs font-medium text-muted-foreground">
						{flagged.length} 个工具声明了敏感操作
					</h3>
					{flagged.map((tool) => {
						const a = tool.annotations;
						return (
							<details key={tool.id} className="border-b py-3 [overflow-wrap:anywhere]">
								<summary>
									{toolCopy(tool).name}　
									<span className="text-xs text-muted-foreground">{toolCautions(tool)}</span>
								</summary>
								<div className="ml-4 mt-2 flex flex-col gap-1.5 text-xs">
									<p>{packName(tool)}</p>
									{a.destructiveHint && <p>核对文件或数据范围，必要时先备份。</p>}
									{a.requiresScreenCapture && <p>截图前请隐藏屏幕上的敏感信息。</p>}
									{a.requiresInputControl && <p>确认当前窗口和输入目标，避免误操作。</p>}
									{a.openWorldHint && <p>检查要发送给外部服务的内容。</p>}
									{a.requiresAdmin && <p>检查操作是否确实需要管理员权限。</p>}
									<TechnicalDetails label="工具声明" value={tool.annotations} />
								</div>
							</details>
						);
					})}
				</section>
			)}
			{flagged.length < tools.length && (
				<details>
					<summary>未声明敏感操作的工具（{tools.length - flagged.length}）</summary>
					<p className="mt-2 text-xs text-muted-foreground [overflow-wrap:anywhere]">
						{tools
							.filter((tool) => !toolCautions(tool))
							.map((tool) => toolCopy(tool).name)
							.join("、")}
					</p>
				</details>
			)}
		</Page>
	);
}
