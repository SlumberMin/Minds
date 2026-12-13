import type { JsonValue } from "@minds/runtime-contract";
import { ChevronRight } from "lucide-react";
import { memo } from "react";
import { useContextMenu } from "../../../components/context-menu";
import type { ToolCallEntry } from "../model/tool-call-state";
import { toolPaths } from "../model/tool-target";
import { CopyButton } from "./copy-button";
import { ToolCallError, ToolCallRow } from "./tool-call-row";
import { useDisclosure } from "./transcript-disclosure";

/** Where a path should open; supplied by the shell, never resolved here. */
export type OpenPathHandler = (path: string, kind: "file" | "diff" | "checks") => void;

interface ToolCallItemProps {
	call: ToolCallEntry;
	live: boolean;
	/** Absent in surfaces that cannot navigate, e.g. a read-only transcript. */
	onOpenPath?: OpenPathHandler;
}

/**
 * One tool call, collapsed to a row and expandable into what it actually did.
 *
 * The collapsed row answers "did it work, what did it touch, how long did it
 * take". The expanded view answers the next three questions a reader has —
 * with what arguments, what came back, and which files it names — without
 * leaving the transcript.
 */
export const ToolCallItem = memo(function ToolCallItem({
	call,
	live,
	onOpenPath,
}: ToolCallItemProps) {
	const paths = toolPaths(call.input);
	const menu = useContextMenu();
	const first = paths[0];
	const [open, toggle] = useDisclosure(`tool:${call.id}`);

	return (
		<div className="min-w-0">
			{menu.element}
			<button
				type="button"
				aria-expanded={open}
				onClick={toggle}
				className="group flex w-full cursor-pointer items-center gap-1.5 rounded-md px-1 py-1 text-left select-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none active:bg-muted"
				onContextMenu={(event) =>
					menu.openAt(event, [
						{
							label: "复制输出",
							disabled: call.output === "",
							run: () => void navigator.clipboard?.writeText(call.output),
						},
						{
							label: "查看文件",
							disabled: !first || !onOpenPath,
							run: () => first && onOpenPath?.(first, "file"),
						},
						{
							label: "查看差异",
							disabled: !first || !onOpenPath,
							run: () => first && onOpenPath?.(first, "diff"),
						},
					])
				}
			>
				<ChevronRight
					size={14}
					strokeWidth={1.5}
					aria-hidden="true"
					className="shrink-0 text-muted-foreground transition-transform duration-(--motion-fast) group-aria-expanded:rotate-90 motion-reduce:transition-none"
				/>
				<span className="min-w-0 flex-1">
					<ToolCallRow call={call} live={live} />
				</span>
			</button>
			{!open && call.error && (
				<p className="line-clamp-2 pl-6 text-xs break-words text-destructive">{call.error}</p>
			)}
			{open && (
				<div className="space-y-2.5 py-2 pl-6">
					<p className="text-2xs break-words text-muted-foreground">
						工具 <code className="font-mono">{call.tool}</code>
					</p>
					{call.input !== null && <ToolCallInput input={call.input} />}
					{paths.length > 0 && onOpenPath && <ToolCallPaths paths={paths} onOpen={onOpenPath} />}
					<ToolCallOutput call={call} />
					<ToolCallError call={call} />
				</div>
			)}
		</div>
	);
});

function ToolCallInput({ input }: { input: JsonValue }) {
	return (
		<div>
			<p className="mb-1 text-2xs text-muted-foreground">输入参数</p>
			<pre className="max-h-48 overflow-auto rounded-md bg-code px-2 py-1.5 font-mono text-2xs whitespace-pre-wrap text-muted-foreground">
				{JSON.stringify(input, null, 2)}
			</pre>
		</div>
	);
}

function ToolCallPaths({ paths, onOpen }: { paths: string[]; onOpen: OpenPathHandler }) {
	return (
		<div>
			<p className="mb-1 text-2xs text-muted-foreground">相关路径</p>
			<ul className="space-y-1">
				{paths.map((path) => (
					<li key={path} className="flex items-center gap-2">
						<span className="min-w-0 flex-1 truncate font-mono text-2xs" title={path}>
							{path}
						</span>
						<button
							type="button"
							className="minds-pressable shrink-0 rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={() => onOpen(path, "file")}
						>
							打开
						</button>
						<button
							type="button"
							className="minds-pressable shrink-0 rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={() => onOpen(path, "diff")}
						>
							差异
						</button>
					</li>
				))}
			</ul>
		</div>
	);
}

function ToolCallOutput({ call }: { call: ToolCallEntry }) {
	if (call.output.length === 0) {
		return <p className="text-2xs text-muted-foreground">没有输出。</p>;
	}
	return (
		<div>
			<div className="mb-1 flex items-center justify-between gap-2">
				<p className="text-2xs text-muted-foreground">输出</p>
				<CopyButton text={call.output} label="复制输出" />
			</div>
			<pre className="max-h-64 overflow-auto rounded-md bg-code px-2 py-1.5 font-mono text-2xs whitespace-pre-wrap text-muted-foreground">
				{call.output}
			</pre>
		</div>
	);
}
