import type { UiRequest } from "@minds/runtime-contract";
import { ExternalLink, MessageSquareText, ShieldAlert } from "lucide-react";

/** Chinese wording for the runtime's approval titles; unknown text passes through. */
export function zhTitle(title: string): string {
	const match = /^Allow tool: (\S+)\s*(?:Command:\s*)?([\s\S]*)$/.exec(title);
	if (!match) return title;
	const [, tool, rest] = match;
	return rest ? `允许工具 ${tool} 执行：${rest}` : `允许使用工具 ${tool}？`;
}

/** A write is the risky case; reads and plain tool calls stay neutral. */
function riskOf(request: UiRequest): { label: string; high: boolean } | null {
	if (request.kind !== "approval") return null;
	const writes = request.paths.some((path) => path.access === "write");
	return writes ? { label: "写入", high: true } : { label: "需批准", high: false };
}

/** Icon + title + risk badge: the first line every interaction card shares. */
export function InteractionCardHeader({ request }: { request: UiRequest }) {
	const risk = riskOf(request);
	const Icon =
		request.kind === "approval"
			? ShieldAlert
			: request.kind === "open-url"
				? ExternalLink
				: MessageSquareText;
	return (
		<header className="flex items-start gap-2.5">
			<span
				aria-hidden="true"
				className="mt-px flex size-6 shrink-0 items-center justify-center rounded-md bg-[var(--tint-soft)] text-primary"
			>
				<Icon size={13} strokeWidth={1.75} />
			</span>
			<h3 className="min-w-0 flex-1 pt-0.5 text-sm leading-snug font-medium break-words">
				{request.kind === "open-url" ? "需要你在浏览器里完成" : zhTitle(request.title)}
			</h3>
			{risk && (
				<span
					className={
						risk.high
							? "mt-0.5 shrink-0 rounded-full border border-destructive/40 px-2 py-0.5 text-2xs text-destructive"
							: "mt-0.5 shrink-0 rounded-full bg-muted px-2 py-0.5 text-2xs text-muted-foreground"
					}
				>
					{risk.label}
				</span>
			)}
		</header>
	);
}
