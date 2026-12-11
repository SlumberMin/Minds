import { FileText, Image } from "lucide-react";

import type { ExecutionResult } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

interface ContentItem {
	type: string;
	id: string;
	data?: unknown;
	text?: string;
	mimeType?: string;
	resource?: { uri?: string; mimeType?: string; text?: string };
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
			<div className="flex flex-col gap-2 rounded-lg border p-3">
				<div className="flex items-center gap-2 text-xs text-muted-foreground">
					<Image size={13} aria-hidden="true" />
					<span>图片 · {item.mimeType}</span>
				</div>
				<img src={src} alt="工具输出" className="max-h-64 rounded object-contain" />
			</div>
		);
	}
	return (
		<div className="flex flex-col gap-2 rounded-lg border p-3">
			<div className="flex items-center gap-2 text-xs text-muted-foreground">
				<FileText size={13} aria-hidden="true" />
				<span>{item.mimeType ?? "text/plain"}</span>
			</div>
			<pre className="max-h-48 overflow-auto rounded bg-accent p-2 text-xs">{item.text}</pre>
		</div>
	);
}

export function ArtifactViewer() {
	const lastResult = useToolsStore((s) => s.lastResult);

	if (!lastResult) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				执行工具后，产物将显示在此处
			</div>
		);
	}

	const artifacts = extractArtifacts((lastResult as ExecutionResult).content as unknown[]);

	if (artifacts.length === 0) {
		return (
			<div className="flex flex-col gap-3 p-4">
				<h3 className="text-sm font-medium">产物查看器</h3>
				<div className="rounded-lg border p-4 text-sm text-muted-foreground">
					本次执行未产生可视化产物。
				</div>
				<pre className="max-h-48 overflow-auto rounded bg-accent p-2 text-xs">
					{JSON.stringify((lastResult as ExecutionResult).content, null, 2)}
				</pre>
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-3 p-4">
			<h3 className="text-sm font-medium">产物查看器 · {artifacts.length} 项</h3>
			<div className="flex flex-col gap-3">
				{artifacts.map((item) => (
					<ArtifactCard key={item.id} item={item} />
				))}
			</div>
		</div>
	);
}
