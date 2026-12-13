import type { JsonValue } from "@minds/runtime-contract";
import { PackageOpen } from "lucide-react";
import { toolCopy } from "../model/tool-display";
import { type ExecutionResult, useToolsStore } from "../model/tools-store";
import { STATUS_META } from "./execution-history";
import {
	Badge,
	EmptyState,
	formatMs,
	KeyValue,
	Page,
	PageHeader,
	Section,
	TechnicalDetails,
} from "./kit";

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

const LABELS = new Map(
	Object.entries({
		pattern: "查找内容",
		count: "数量",
		files: "文件",
		matches: "匹配结果",
		path: "路径",
		input: "来源",
		output: "保存位置",
		size: "大小（字节）",
		file_size: "大小（字节）",
		is_file: "文件",
		is_dir: "文件夹",
		readable: "可读取",
		writable: "可写入",
		width: "宽度（像素）",
		height: "高度（像素）",
		format: "格式",
		color_type: "颜色类型",
		sha256: "SHA-256",
		os: "操作系统",
		arch: "系统架构",
		computer_name: "计算机名",
		processes: "进程",
		windows: "窗口",
		displays: "显示器",
		total_bytes: "总计（字节）",
		available_bytes: "可用（字节）",
		used_bytes: "已用（字节）",
		usage_percent: "占用比例（%）",
		error: "错误",
		message: "说明",
		title: "标题",
		text: "文本",
	}),
);

function valueText(value: JsonValue): string {
	if (value === null) return "未知";
	if (typeof value === "boolean") return value ? "是" : "否";
	if (Array.isArray(value)) {
		return value.length && value.every((v) => typeof v === "string")
			? value.join("\n")
			: `${value.length} 项`;
	}
	return typeof value === "object" ? "见原始结果" : String(value);
}

function DataPreview({ data }: { data: JsonValue }) {
	if (data === null || Array.isArray(data) || typeof data !== "object")
		return <p>{valueText(data)}</p>;
	const rows = Object.entries(data).flatMap(([key, value]) => {
		const label = LABELS.get(key);
		return label ? [{ label, value: valueText(value) }] : [];
	});
	if (!rows.length) return <p>工具返回了结构化数据，展开「原始结果」查看。</p>;
	return (
		<div className="max-h-60 overflow-auto whitespace-pre-wrap">
			<KeyValue items={rows} />
		</div>
	);
}

export function ToolOutput({ result }: { result: ExecutionResult }) {
	const outcome = result.status;
	const status =
		outcome.type === "error" && outcome.code === "permission_denied" ? "denied" : outcome.type;
	const meta = STATUS_META[status];
	const artifacts = extractArtifacts(result.content);
	const data = result.content.flatMap((item, index) =>
		item.type === "json" ? [{ index, data: item.data }] : [],
	);
	return (
		<Section
			title="上次运行结果"
			actions={
				<div className="flex items-center gap-2 text-xs tabular-nums" role="status">
					<Badge tone={meta.tone}>{meta.label}</Badge>
					{formatMs(result.metadata.durationMs)}
				</div>
			}
		>
			{status === "denied" && (
				<p role="alert">这次操作没有获得权限。需要你确认的操作，请在对话中发起。</p>
			)}
			{status === "timed-out" && (
				<p role="alert">等待工具返回结果超时。请先检查操作是否已生效，再决定是否重试。</p>
			)}
			{status === "error" && <p role="alert">工具未能完成操作。请检查输入内容和下方错误详情。</p>}
			{!result.content.length && !result.artifacts.length && (
				<p className="text-xs text-muted-foreground">工具没有返回内容。</p>
			)}
			{status === "success" && (
				<>
					{artifacts.map((item) =>
						item.type === "image" && typeof item.data === "string" ? (
							<img
								key={item.id}
								src={
									item.data.startsWith("data:")
										? item.data
										: `data:${item.mimeType};base64,${item.data}`
								}
								alt="工具输出"
								className="max-h-72 object-contain"
							/>
						) : (
							<p
								key={item.id}
								className="max-h-60 overflow-auto whitespace-pre-wrap rounded-lg bg-muted p-3 text-xs [overflow-wrap:anywhere]"
							>
								{item.text}
							</p>
						),
					)}
					{data.map(
						(item) =>
							!artifacts.some((a) => a.id.startsWith(`${item.index}:`)) && (
								<DataPreview key={item.index} data={item.data} />
							),
					)}
					{result.artifacts.map((file) => (
						<p className="text-xs [overflow-wrap:anywhere]" key={file.id}>
							{file.name}　{file.path}
						</p>
					))}
					{result.content.length > 0 &&
						!data.length &&
						!artifacts.length &&
						!result.artifacts.length && <p>工具返回了资源引用，展开「原始结果」查看。</p>}
				</>
			)}
			<TechnicalDetails label={status === "success" ? "原始结果" : "返回详情"} value={result} />
		</Section>
	);
}

export function ArtifactViewer() {
	const { lastResult, resultToolId, tools } = useToolsStore();
	const tool = tools.find((item) => item.id === resultToolId);
	if (!lastResult)
		return (
			<EmptyState
				icon={<PackageOpen size={20} strokeWidth={1.5} aria-hidden="true" />}
				title="还没有工具结果"
				description="在「使用工具」里选择并运行一个工具，这里会显示最近一次手动运行的结果。"
			/>
		);
	return (
		<Page>
			<PageHeader
				title={tool ? toolCopy(tool).name : (resultToolId ?? "工具结果")}
				description="仅保留最近一次手动运行的结果。"
			/>
			<ToolOutput result={lastResult} />
		</Page>
	);
}
