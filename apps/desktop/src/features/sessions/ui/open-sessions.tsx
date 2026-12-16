import { cn } from "@minds/ui";
import { Square, X } from "lucide-react";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { MAX_OPEN_SESSIONS } from "../../conversation/model/session-state-cache";

/** Includes fresh sessions before an entry exists in the history index. */
export function OpenSessions() {
	const sessions = useConversationStore((s) => s.sessions);
	const active = useConversationStore((s) => s.sessionId);
	const focus = useConversationStore((s) => s.focusSession);
	const stop = useConversationStore((s) => s.stopSession);
	if (!sessions.length) return null;
	return (
		<section
			className="max-h-[42%] shrink-0 overflow-y-auto border-b border-border px-2 pb-2"
			aria-label="已打开的对话"
		>
			<p className="px-2 py-1 text-2xs text-muted-foreground">
				已打开 {sessions.length} / {MAX_OPEN_SESSIONS}
			</p>
			<ul>
				{sessions.map((item) => {
					const action = item.error ? "重试停止" : item.working ? "停止并关闭" : "关闭";
					return (
						<li key={item.id}>
							<div
								className={cn(
									"flex items-center gap-1 rounded-md",
									item.id === active && "bg-sidebar-accent",
								)}
							>
								<button
									type="button"
									disabled={item.closing}
									aria-current={item.id === active || undefined}
									className="minds-pressable flex min-w-0 flex-1 items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-60"
									title={item.title}
									onClick={() => focus(item.id)}
								>
									<span className="min-w-0 flex-1 truncate">{item.title}</span>
									<span
										className={cn(
											"shrink-0 text-2xs",
											item.error ? "text-destructive" : "text-muted-foreground",
										)}
									>
										{item.label}
									</span>
								</button>
								<button
									type="button"
									disabled={item.closing}
									aria-label={`${action}「${item.title}」`}
									title={action}
									className="minds-pressable grid size-7 shrink-0 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
									onClick={() => void stop(item.id)}
								>
									{item.working || item.error ? <Square size={12} /> : <X size={14} />}
								</button>
							</div>
							{item.error && (
								<p role="alert" className="px-2 text-2xs wrap-anywhere text-destructive">
									{item.error}
								</p>
							)}
						</li>
					);
				})}
			</ul>
			<p className="px-2 pt-1 text-2xs text-muted-foreground">
				切换对话或隐藏到托盘会继续运行。退出应用会停止全部任务。
			</p>
		</section>
	);
}
