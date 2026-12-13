import { FileText, Image, PackageOpen } from "lucide-react";

import type { ExecutionResult } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { Badge, EmptyState, Page, PageHeader, Section } from "./kit";

interface ContentItem {
	type: string;
	id: string;
	data?: unknown;
	text?: string;
	mimeType?: string;
}

function extractArtifacts(content: ExecutionResult["content"]): ContentItem[] {
	const artifacts: ContentItem[] = [];
	for (const [index, item] of content.entries()) {
		if (item.type === "text" && item.text) {
			artifacts.push({ type: "text", id: String(index), text: item.text });
		}
		// MCP tools can return an embedded resource inside their JSON payload.
		if (
			item.type !== "json" ||
			!item.data ||
			typeof item.data !== "object" ||
			Array.isArray(item.data)
		)
			continue;
		const items = item.data.content;
		if (!Array.isArray(items)) continue;
		for (const [part, block] of items.entries()) {
			if (!block || typeof block !== "object" || Array.isArray(block)) continue;
			const source = block.type === "resource" ? block.resource : block;
			if (!source || typeof source !== "object" || Array.isArray(source)) continue;
			const id = `${index}:${part}`;
			const mimeType = typeof source.mimeType === "string" ? source.mimeType : undefined;
			const data = source.data ?? source.blob;
			if (typeof data === "string" && mimeType?.startsWith("image/")) {
				artifacts.push({ type: "image", id, data, mimeType });
			} else if (typeof source.text === "string") {
				artifacts.push({ type: "text", id, text: source.text, mimeType });
			}
		}
	}
	return artifacts;
}

function ArtifactCard({ item }: { item: ContentItem }) {
	if (item.type === "image" && typeof item.data === "string") {
		const src = item.data.startsWith("data:")
			? item.data
			: `data:${item.mimeType ?? "image/png"};base64,${item.data}`;
		return (
			<Section
				title="图片"
				icon={<Image size={13} aria-hidden="true" />}
				actions={<Badge tone="muted">{item.mimeType}</Badge>}
			>
				<div className="flex justify-center rounded-lg bg-muted p-3">
					<img src={src} alt="工具输出" className="max-h-72 rounded object-contain" />
				</div>
			</Section>
		);
	}
	return (
		<Section
			title="文本"
			icon={<FileText size={13} aria-hidden="true" />}
			actions={<Badge tone="muted">{item.mimeType ?? "text/plain"}</Badge>}
		>
			<pre className="max-h-60 overflow-auto whitespace-pre-wrap rounded-lg bg-muted p-3 font-mono text-xs">
				{item.text}
			</pre>
		</Section>
	);
}

export function ArtifactViewer() {
	const lastResult = useToolsStore((s) => s.lastResult);

	if (!lastResult) {
		return (
			<EmptyState
				icon={<PackageOpen size={18} aria-hidden="true" />}
				title="还没有产物"
				description="在「工具」页执行一个工具后，它输出的文本和图片会显示在这里。"
			/>
		);
	}

	const content = lastResult.content;
	const artifacts = extractArtifacts(content);

	return (
		<Page>
			<PageHeader
				title="产物"
				description="最近一次执行输出的内容。"
				actions={
					<span className="text-2xs tabular-nums text-muted-foreground">{artifacts.length} 项</span>
				}
			/>
			{artifacts.length === 0 ? (
				<Section title="原始输出" icon={<FileText size={13} aria-hidden="true" />}>
					<p className="text-xs text-muted-foreground">本次执行未产生可视化产物。</p>
					<pre className="max-h-60 overflow-auto rounded-lg bg-muted p-3 font-mono text-xs">
						{JSON.stringify(content, null, 2)}
					</pre>
				</Section>
			) : (
				artifacts.map((item) => <ArtifactCard key={item.id} item={item} />)
			)}
		</Page>
	);
}
