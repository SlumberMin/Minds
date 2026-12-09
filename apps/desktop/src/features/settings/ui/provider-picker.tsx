import { Button, IconButton } from "@minds/ui";
import { ArrowUpRight, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { LoginProviderDto } from "../../../bridge/runtime-query";

const INITIAL_COUNT = 6;

export function ProviderPicker({
	providers,
	pending,
	error,
	onClose,
	onConnect,
}: {
	providers: LoginProviderDto[];
	pending: string | null;
	error: string | null;
	onClose: () => void;
	onConnect: (provider: LoginProviderDto) => void;
}) {
	const [query, setQuery] = useState("");
	const [expanded, setExpanded] = useState(false);
	const dialog = useRef<HTMLDialogElement>(null);
	const search = useRef<HTMLInputElement>(null);

	useEffect(() => {
		const element = dialog.current;
		if (element && !element.open) element.showModal();
		search.current?.focus();
	}, []);

	const term = query.trim().toLowerCase();
	const matches = providers
		.filter((provider) => provider.available && !provider.authenticated)
		.filter((provider) => `${provider.name} ${provider.id}`.toLowerCase().includes(term))
		.sort((a, b) => (a.name || a.id).localeCompare(b.name || b.id));
	const visible = term || expanded ? matches : matches.slice(0, INITIAL_COUNT);

	return (
		<dialog
			ref={dialog}
			aria-labelledby="provider-picker-title"
			onClose={onClose}
			className="provider-dialog minds-modal-in"
		>
			<header className="flex items-start justify-between gap-3">
				<div>
					<h2 id="provider-picker-title" className="text-xl font-semibold tracking-tight">
						添加服务商
					</h2>
					<p className="mt-1 text-sm text-muted-foreground">选择一个服务商，在浏览器中完成登录。</p>
				</div>
				<IconButton label="关闭" size="lg" variant="ghost" onClick={() => dialog.current?.close()}>
					<X size={17} aria-hidden="true" />
				</IconButton>
			</header>
			<label className="settings-search mt-4">
				<Search size={17} aria-hidden="true" />
				<span className="sr-only">搜索服务商</span>
				<input
					ref={search}
					type="search"
					placeholder="搜索名称…"
					value={query}
					onChange={(event) => setQuery(event.target.value)}
				/>
			</label>
			{error && (
				<p className="mt-3 text-sm text-destructive" role="alert">
					{error}
				</p>
			)}
			{visible.length > 0 ? (
				<ul className="settings-card-list provider-results">
					{visible.map((provider) => (
						<li key={provider.id} className="settings-record">
							<span className="min-w-0 flex-1 truncate" title={provider.name || provider.id}>
								{provider.name || provider.id}
							</span>
							<Button
								size="lg"
								variant="ghost"
								aria-label={`登录 ${provider.name || provider.id}`}
								disabled={pending !== null}
								loading={pending === provider.id}
								loadingLabel="正在开始登录"
								onClick={() => onConnect(provider)}
								icon={<ArrowUpRight size={14} aria-hidden="true" />}
							>
								登录
							</Button>
						</li>
					))}
				</ul>
			) : (
				<p className="py-6 text-sm text-muted-foreground" role="status">
					没有匹配的服务商。
				</p>
			)}
			{visible.length < matches.length && (
				<Button className="mt-3" variant="ghost" onClick={() => setExpanded(true)}>
					查看全部 {matches.length} 个可连接服务商
				</Button>
			)}
		</dialog>
	);
}
