import { useEffect, useState } from "react";
import { HOOK_EVENTS, type HookEvent } from "../../../bridge";
import { useApprovalPolicyStore } from "../model/approval-policy-store";

/**
 * Hook scripts run when one of the seven supported events fires. A hook can
 * only tighten: it may refuse an approval, but never approve on the user's
 * behalf. Commands are shell strings and run with the user's own privileges.
 *
 * The host runs them, once, when an approval answer could actually allow
 * something — so a script is never executed twice for the same decision.
 */
export function HooksSection() {
	const hooks = useApprovalPolicyStore((state) => state.policy.hooks);
	const error = useApprovalPolicyStore((state) => state.error);
	const ensureLoaded = useApprovalPolicyStore((state) => state.ensureLoaded);
	const addHook = useApprovalPolicyStore((state) => state.addHook);
	const removeHook = useApprovalPolicyStore((state) => state.removeHook);

	const [event, setEvent] = useState<HookEvent>("permission-request");
	const [command, setCommand] = useState("");
	const [matcher, setMatcher] = useState("");
	const [timeoutS, setTimeoutS] = useState(10);
	const [statusMessage, setStatusMessage] = useState("");

	useEffect(() => {
		void ensureLoaded();
	}, [ensureLoaded]);

	const submit = () => {
		const trimmed = command.trim();
		if (!trimmed) return;
		addHook({
			id: `hook-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
			event,
			command: trimmed,
			matcher: matcher.trim() || undefined,
			timeoutS: Math.min(300, Math.max(1, timeoutS)),
			statusMessage: statusMessage.trim() || undefined,
		});
		setCommand("");
		setMatcher("");
		setStatusMessage("");
	};

	return (
		<section aria-labelledby="hooks-heading" className="mt-4">
			<h3 id="hooks-heading" className="text-sm font-medium">
				生命周期钩子
			</h3>
			<p className="mt-1 text-2xs text-muted-foreground">
				脚本从标准输入收到事件 JSON；退出码 2 在审批 / 发问 /
				工具前事件中表示阻断。钩子只能拒绝，不能替你批准。
			</p>

			{hooks.length > 0 && (
				<ul className="mt-2 space-y-1">
					{hooks.map((hook) => (
						<li
							key={hook.id}
							className="flex items-center justify-between gap-2 rounded-md border border-border px-2 py-1.5"
						>
							<div className="min-w-0">
								<span className="font-mono text-2xs text-muted-foreground">{hook.event}</span>
								{hook.matcher && (
									<span className="ml-1.5 font-mono text-2xs text-muted-foreground">
										[{hook.matcher}]
									</span>
								)}
								<p className="truncate font-mono text-2xs" title={hook.command}>
									{hook.command}
								</p>
							</div>
							<button
								type="button"
								aria-label={`删除钩子 ${hook.id}`}
								onClick={() => removeHook(hook.id)}
								className="shrink-0 rounded-md border border-border px-2 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							>
								删除
							</button>
						</li>
					))}
				</ul>
			)}

			<div className="mt-2 grid gap-2">
				<label className="flex flex-col gap-1 text-2xs text-muted-foreground">
					事件
					<select
						value={event}
						onChange={(change) => setEvent(change.target.value as HookEvent)}
						className="rounded-md border border-input bg-card px-2 py-1 text-xs text-foreground"
					>
						{HOOK_EVENTS.map((item) => (
							<option key={item} value={item}>
								{item}
							</option>
						))}
					</select>
				</label>
				<label className="flex flex-col gap-1 text-2xs text-muted-foreground">
					匹配工具（留空为全部，管道分隔）
					<input
						value={matcher}
						onChange={(change) => setMatcher(change.target.value)}
						placeholder="Bash|Write"
						className="rounded-md border border-input bg-card px-2 py-1 font-mono text-xs text-foreground"
					/>
				</label>
				<label className="flex flex-col gap-1 text-2xs text-muted-foreground">
					命令
					<input
						value={command}
						onChange={(change) => setCommand(change.target.value)}
						placeholder="node C:/path/to/hook.cjs"
						className="rounded-md border border-input bg-card px-2 py-1 font-mono text-xs text-foreground"
					/>
				</label>
				<label className="flex flex-col gap-1 text-2xs text-muted-foreground">
					超时（秒）
					<input
						type="number"
						min={1}
						max={300}
						value={timeoutS}
						onChange={(change) => setTimeoutS(Number(change.target.value))}
						className="rounded-md border border-input bg-card px-2 py-1 text-xs text-foreground"
					/>
				</label>
				<label className="flex flex-col gap-1 text-2xs text-muted-foreground">
					进行中提示（可选）
					<input
						value={statusMessage}
						onChange={(change) => setStatusMessage(change.target.value)}
						placeholder="正在检查权限…"
						className="rounded-md border border-input bg-card px-2 py-1 text-xs text-foreground"
					/>
				</label>
				<button
					type="button"
					disabled={!command.trim()}
					onClick={submit}
					className="justify-self-start rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
				>
					添加钩子
				</button>
			</div>
			{error && (
				<p role="alert" className="mt-1 text-2xs text-destructive">
					{error}
				</p>
			)}
		</section>
	);
}
