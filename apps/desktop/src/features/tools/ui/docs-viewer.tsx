import { Button } from "@minds/ui";
import { AlertTriangle, BookOpen, Download, Library, Upload } from "lucide-react";
import { useState } from "react";

import {
	exportToolBundle,
	generateAllDocumentation,
	generateToolDocumentation,
	importToolBundle,
} from "../api/tools-api";
import { useToolsStore } from "../model/tools-store";

import { EmptyState, Page, PageHeader, Skeleton } from "./kit";

export function DocsViewer() {
	const tools = useToolsStore((s) => s.tools);
	const [selectedToolId, setSelectedToolId] = useState<string | null>(null);
	const [showingAll, setShowingAll] = useState(false);
	const [docContent, setDocContent] = useState<string | null>(null);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState<string | null>(null);

	const loadDoc = async (toolId: string) => {
		setLoading(true);
		setError(null);
		try {
			const doc = await generateToolDocumentation(toolId);
			setDocContent(doc);
			setSelectedToolId(toolId);
			setShowingAll(false);
		} catch (err) {
			setError(String(err));
		} finally {
			setLoading(false);
		}
	};

	const loadAllDocs = async () => {
		setLoading(true);
		setError(null);
		try {
			const doc = await generateAllDocumentation();
			setDocContent(doc);
			setSelectedToolId(null);
			setShowingAll(true);
		} catch (err) {
			setError(String(err));
		} finally {
			setLoading(false);
		}
	};

	const handleExport = async () => {
		try {
			await exportToolBundle(undefined, "tool-bundle.json");
		} catch (err) {
			setError(String(err));
		}
	};

	const handleImport = async () => {
		try {
			await importToolBundle("tool-bundle.json");
		} catch (err) {
			setError(String(err));
		}
	};

	const selectedName = tools.find((t) => t.id === selectedToolId)?.name;

	return (
		<div className="flex h-full min-h-0 flex-1">
			<aside className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex items-center justify-between gap-2 border-b px-4 py-3">
					<div className="flex min-w-0 flex-col gap-0.5">
						<h2 className="text-sm font-semibold tracking-tight">文档</h2>
						<p className="text-2xs tabular-nums text-muted-foreground">{tools.length} 个工具</p>
					</div>
					<Button
						type="button"
						size="sm"
						variant={showingAll ? "secondary" : "ghost"}
						icon={<Library size={13} aria-hidden="true" />}
						onClick={() => void loadAllDocs()}
					>
						全部
					</Button>
				</div>
				<ul className="flex flex-1 flex-col gap-0.5 overflow-y-auto p-2">
					{tools.map((tool) => {
						const active = selectedToolId === tool.id;
						return (
							<li key={tool.id}>
								<button
									type="button"
									onClick={() => void loadDoc(tool.id)}
									aria-current={active ? "true" : undefined}
									className={`w-full truncate rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
										active
											? "bg-[var(--tint-soft)] font-medium text-[var(--tint)]"
											: "hover:bg-accent"
									}`}
								>
									{tool.name}
								</button>
							</li>
						);
					})}
				</ul>
				<div className="flex gap-1 border-t p-2">
					<Button
						type="button"
						size="sm"
						variant="ghost"
						icon={<Download size={13} aria-hidden="true" />}
						onClick={() => void handleExport()}
					>
						导出
					</Button>
					<Button
						type="button"
						size="sm"
						variant="ghost"
						icon={<Upload size={13} aria-hidden="true" />}
						onClick={() => void handleImport()}
					>
						导入
					</Button>
				</div>
			</aside>

			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
				{loading ? (
					<Page>
						<div role="status" aria-busy="true" aria-label="加载中" className="flex flex-col gap-2">
							<Skeleton className="h-5 w-48" />
							<Skeleton className="h-3 w-72" />
							<Skeleton className="mt-3 h-64 w-full rounded-xl" />
						</div>
					</Page>
				) : error ? (
					<EmptyState
						icon={<AlertTriangle size={18} aria-hidden="true" className="text-destructive" />}
						title="操作失败"
						description={error}
					/>
				) : docContent ? (
					<Page>
						<PageHeader
							title={showingAll ? "全部工具文档" : (selectedName ?? "工具文档")}
							description="根据工具清单自动生成。"
						/>
						<pre className="whitespace-pre-wrap rounded-xl border bg-card p-4 font-mono text-xs leading-relaxed shadow-sm">
							{docContent}
						</pre>
					</Page>
				) : (
					<EmptyState
						icon={<BookOpen size={18} aria-hidden="true" />}
						title="选择一个工具查看文档"
						description="也可以一次生成全部工具的文档。"
						action={
							<Button
								type="button"
								size="sm"
								variant="secondary"
								onClick={() => void loadAllDocs()}
							>
								生成全部文档
							</Button>
						}
					/>
				)}
			</div>
		</div>
	);
}
