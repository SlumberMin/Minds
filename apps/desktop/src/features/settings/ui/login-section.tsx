import { Button } from "@minds/ui";
import { ChevronRight, CircleCheck, Link2, Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { isTauriHost } from "../../../bridge";
import { type LoginProviderDto, loginProviders } from "../../../bridge/runtime-query";
import { beginLogin } from "../../../bridge/settings";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { CustomProviderForm } from "./custom-provider-form";
import { ProviderPicker } from "./provider-picker";

type Snapshot =
	| { session: string; providers: LoginProviderDto[] }
	| { session: string; failed: true };

export function LoginSection({ onOpenConversation }: { onOpenConversation: () => void }) {
	const sessionId = useConversationStore((state) => state.sessionId);
	const phase = useConversationStore((state) => state.phase);
	const enabled = isTauriHost && sessionId !== null && phase !== "opening" && phase !== "failed";
	const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
	const [revision, setRevision] = useState(0);
	const [pickerOpen, setPickerOpen] = useState(false);
	const [pending, setPending] = useState<string | null>(null);
	const [started, setStarted] = useState<{ session: string; name: string } | null>(null);
	const [failure, setFailure] = useState<string | null>(null);

	// biome-ignore lint/correctness/useExhaustiveDependencies: refreshing repeats the current session query
	useEffect(() => {
		if (!enabled || !sessionId) return;
		let active = true;
		void loginProviders(sessionId).then(
			(providers) => {
				if (active) setSnapshot({ session: sessionId, providers });
			},
			() => {
				if (active) setSnapshot({ session: sessionId, failed: true });
			},
		);
		return () => {
			active = false;
		};
	}, [enabled, sessionId, revision]);

	const current = enabled && snapshot?.session === sessionId ? snapshot : null;
	const providers = current && "providers" in current ? current.providers : null;
	const connected = providers?.filter((provider) => provider.authenticated) ?? [];
	const failed = current !== null && "failed" in current;
	const canAdd = providers?.some((provider) => provider.available && !provider.authenticated);
	const startedName = started?.session === sessionId ? started.name : null;

	async function connect(provider: LoginProviderDto) {
		if (!enabled || !sessionId || pending) return;
		setPending(provider.id);
		setFailure(null);
		try {
			await beginLogin(sessionId, provider.id);
			setStarted({ session: sessionId, name: provider.name || provider.id });
			setPickerOpen(false);
		} catch {
			setFailure("无法开始网页登录。请确认当前对话仍能连接，再试一次。");
		} finally {
			setPending(null);
		}
	}

	function refresh() {
		setSnapshot(null);
		setRevision((value) => value + 1);
	}

	return (
		<section className="settings-card" aria-labelledby="connections-title">
			<div className="settings-card-heading">
				<span className="settings-symbol">
					<Link2 size={20} strokeWidth={1.65} aria-hidden="true" />
				</span>
				<div className="min-w-0 flex-1">
					<h2 id="connections-title">服务商连接</h2>
					<p>管理模型服务商的网页登录。</p>
				</div>
				<Button
					size="lg"
					disabled={!canAdd}
					icon={<Plus size={15} aria-hidden="true" />}
					onClick={() => {
						setFailure(null);
						setPickerOpen(true);
					}}
				>
					添加连接
				</Button>
			</div>

			{!enabled ? (
				<p className="settings-card-note">
					{isTauriHost
						? "打开一个已连接引擎的任务后，就能在这里管理登录。"
						: "网页登录可在桌面应用中使用。"}
				</p>
			) : failed ? (
				<div className="settings-card-note flex items-center justify-between gap-3" role="alert">
					<span>暂时无法读取连接状态。</span>
					<Button variant="ghost" onClick={refresh}>
						重试
					</Button>
				</div>
			) : providers === null ? (
				<p className="settings-card-note" role="status">
					正在读取服务商…
				</p>
			) : (
				<>
					{connected.length > 0 ? (
						<ul className="settings-card-list">
							{connected.map((provider) => (
								<li key={provider.id} className="settings-record">
									<span className="min-w-0 flex-1 truncate" title={provider.name || provider.id}>
										{provider.name || provider.id}
									</span>
									<span className="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground">
										<CircleCheck size={15} aria-hidden="true" /> 已登录
									</span>
									{/* §25.8: the recovery action lives on the provider's own row. */}
									<Button
										size="sm"
										variant="ghost"
										loading={pending === provider.id}
										disabled={pending !== null && pending !== provider.id}
										onClick={() => void connect(provider)}
									>
										重新认证
									</Button>
								</li>
							))}
						</ul>
					) : (
						<p className="settings-card-note">
							{providers.length > 0 ? "还没有网页登录的服务商。" : "当前引擎没有提供网页登录。"}
						</p>
					)}
					<div className="mt-2 flex flex-wrap items-center justify-between gap-2">
						<Button variant="ghost" onClick={refresh}>
							刷新状态
						</Button>
						{startedName && (
							<Button
								variant="ghost"
								onClick={onOpenConversation}
								icon={<ChevronRight size={15} aria-hidden="true" />}
							>
								在对话中继续登录 {startedName}
							</Button>
						)}
					</div>
				</>
			)}
			<CustomProviderForm />
			{pickerOpen && providers && (
				<ProviderPicker
					providers={providers}
					pending={pending}
					error={failure}
					onClose={() => setPickerOpen(false)}
					onConnect={(provider) => void connect(provider)}
				/>
			)}
		</section>
	);
}
