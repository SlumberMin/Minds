import { Button } from "@minds/ui";
import { Download, Upload } from "lucide-react";
import { useState } from "react";

import {
	exportToolBundle,
	generateAllDocumentation,
	generateToolDocumentation,
	importToolBundle,
} from "../api/tools-api";
import { useToolsStore } from "../model/tools-store";

export function DocsViewer() {
	const tools = useToolsStore((s) => s.tools);
	const [selectedToolId, setSelectedToolId] = useState<string | null>(null);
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
		} catch (err) {
			setError(String(err));
		} finally {
			setLoading(false);
		}
	};

	const handleExport = async () => {
		try {
			const path = "tool-bundle.json";
			await exportToolBundle(undefined, path);
		} catch (err) {
			setError(String(err));
		}
	};

	const handleImport = async () => {
		try {
			const path = "tool-bundle.json";
			await importToolBundle(path);
		} catch (err) {
			setError(String(err));
		}
	};

	return (
		<div className="flex h-full min-h-0">
			<div className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex items-center justify-between border-b p-3">
					<h2 className="text-sm font-semibold">文档</h2>
					<Button type="button" size="lg" variant="ghost" onClick={() => void loadAllDocs()}>
						全部
					</Button>
				</div>
				<div className="flex-1 overflow-y-auto">
					<div className="flex flex-col gap-1 p-2">
						{tools.map((tool) => (
							<button
								type="button"
								key={tool.id}
								onClick={() => void loadDoc(tool.id)}
								className={`rounded px-2 py-1 text-left text-xs transition-colors hover:bg-accent ${
									selectedToolId === tool.id ? "bg-accent font-medium" : ""
								}`}
							>
								{tool.name}
							</button>
						))}
					</div>
				</div>
				<div className="flex gap-1 border-t p-2">
					<Button
						type="button"
						size="lg"
						variant="ghost"
						icon={<Download size={13} aria-hidden="true" />}
						onClick={() => void handleExport()}
					>
						导出
					</Button>
					<Button
						type="button"
						size="lg"
						variant="ghost"
						icon={<Upload size={13} aria-hidden="true" />}
						onClick={() => void handleImport()}
					>
						导入
					</Button>
				</div>
			</div>

			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto p-4">
				{loading ? (
					<p className="text-sm text-muted-foreground">加载中…</p>
				) : error ? (
					<p className="text-sm text-destructive">{error}</p>
				) : docContent ? (
					<pre className="whitespace-pre-wrap rounded-lg border bg-accent/30 p-4 text-xs">
						{docContent}
					</pre>
				) : (
					<p className="text-sm text-muted-foreground">选择一个工具查看文档</p>
				)}
			</div>
		</div>
	);
}
