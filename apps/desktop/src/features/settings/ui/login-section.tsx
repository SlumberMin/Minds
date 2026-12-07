import { useCallback, useEffect, useState } from "react";
import { isTauriHost } from "../../../bridge";
import { type LoginProviderDto, loginProviders } from "../../../bridge/runtime-query";
import { beginLogin } from "../../../bridge/settings";
import { useConversationStore } from "../../conversation/model/conversation-store";

/**
 * OAuth-capable providers and their login state, read from the runtime.
 *
 * Starting a login submits `HostCommand::Login` on the open session; the flow
 * continues as `open-url` / `input` requests rendered in the conversation view,
 * so the button only kicks it off and points the user there. The list answers
 * the question the key-entry flow cannot: "am I already signed in to this
 * provider through the CLI?"
 */
export function LoginSection() {
	const sessionId = useConversationStore((state) => state.sessionId);
	const [providers, setProviders] = useState<LoginProviderDto[] | null>(null);
	const [failed, setFailed] = useState(false);
	const [pendingId, setPendingId] = useState<string | null>(null);
	const [startedId, setStartedId] = useState<string | null>(null);
	const enabled = isTauriHost && Boolean(sessionId);

	const load = useCallback(async () => {
		if (!enabled) return;
		try {
			setProviders(await loginProviders(sessionId as string));
			setFailed(false);
		} catch {
			setFailed(true);
		}
	}, [enabled, sessionId]);

	useEffect(() => {
		if (!enabled) return;
		setProviders(null);
		setFailed(false);
		setStartedId(null);
		void load();
	}, [enabled, load]);

	const start = useCallback(
		async (providerId: string) => {
			if (!enabled || pendingId) return;
			setPendingId(providerId);
			try {
				await beginLogin(sessionId as string, providerId);
				setStartedId(providerId);
			} catch {
				setStartedId(null);
			} finally {
				setPendingId(null);
			}
		},
		[enabled, pendingId, sessionId],
	);

	return (
		<section className="border-b border-border px-4 py-4">
			<div className="mb-2 flex items-baseline justify-between gap-2">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">登录</h2>
				{enabled && (
					<button
						type="button"
						onClick={() => void load()}
						disabled={providers === null && !failed}
						className="rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
					>
						刷新
					</button>
				)}
			</div>
			{!enabled && (
				<p className="text-2xs text-muted-foreground">
					打开一个会话后，这里显示支持浏览器登录的提供者及其认证状态。
				</p>
			)}
			{enabled && failed && <p className="text-2xs text-muted-foreground">登录状态暂不可用。</p>}
			{enabled && providers !== null && (
				<ul className="space-y-0.5">
					{providers.map((provider) => (
						<li
							key={provider.id}
							className="flex items-center gap-3 rounded-md px-2 py-1 text-2xs hover:bg-accent/50"
						>
							<span className="min-w-0 flex-1 truncate font-mono">
								{provider.name || provider.id}
							</span>
							{provider.authenticated ? (
								<span title="该提供者已有可用的 OAuth 凭据">已认证</span>
							) : provider.available ? (
								<>
									<button
										type="button"
										onClick={() => void start(provider.id)}
										disabled={pendingId !== null}
										title="在当前会话发起浏览器登录；后续步骤在对话视图里完成"
										className="rounded-md border border-border px-2 py-0.5 hover:bg-accent disabled:opacity-40"
									>
										{pendingId === provider.id ? "发起中…" : "登录"}
									</button>
									<span className="text-muted-foreground" title="支持浏览器登录，尚未认证">
										未认证
									</span>
								</>
							) : (
								<span className="text-muted-foreground">不可用</span>
							)}
						</li>
					))}
					{startedId !== null && (
						<li className="px-2 text-2xs text-muted-foreground">
							已在会话中发起登录——请切到对话视图完成浏览器步骤，完成后点「刷新」确认状态。
						</li>
					)}
					{providers.length === 0 && (
						<li className="px-2 text-2xs text-muted-foreground">
							Runtime 没有报告任何支持浏览器登录的提供者。
						</li>
					)}
				</ul>
			)}
		</section>
	);
}
