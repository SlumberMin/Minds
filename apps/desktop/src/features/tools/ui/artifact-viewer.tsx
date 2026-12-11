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

function isImageMime(mime: string | undefined): boolean {
	return !!mime && mime.startsWith("image/");
}

function contentId(type: string, content: string | undefined): string {
	const snippet = (content ?? "").slice(0, 16);
	return `${type}:${snippet.length}:${snippet}`;
}

function extractArtifacts(content: unknown[]): ContentItem[] {
	const artifacts: ContentItem[] = [];
	for (const item of content) {
		if (typeof item !== "object" || item === null) continue;
		const obj = item as Record<string, unknown>;
		if (typeof obj.text === "string" && obj.text.length > 0) {
			artifacts.push({
				type: "text",
				id: contentId("text", obj.text),
				text: obj.text,
				mimeType: obj.mimeType as string | undefined,
			});
		}
		if (typeof obj.data === "string" && isImageMime(obj.mimeType as string)) {
			artifacts.push({
				type: "image",
				id: contentId("image", obj.data),
				data: obj.data,
				mimeType: obj.mimeType as string,
			});
		}
		if (obj.resource && typeof obj.resource === "object") {
			const res = obj.resource as Record<string, unknown>;
			if (isImageMime(res.mimeType as string)) {
				const imgData = (res.text ?? res.data) as string | undefined;
				artifacts.push({
					type: "image",
					id: contentId("image", imgData),
					data: imgData,
					mimeType: res.mimeType as string,
				});
			} else if (typeof res.text === "string") {
				artifacts.push({
					type: "text",
					id: contentId("text", res.text),
					text: res.text,
					mimeType: res.mimeType as string,
				});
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

	const content = (lastResult as ExecutionResult).content as unknown[];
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
