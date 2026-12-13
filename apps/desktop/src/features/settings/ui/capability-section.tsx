import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
	type CapabilityEntry,
	capabilityInstall,
	capabilityList,
	capabilitySetEnabled,
	capabilityVerify,
	isTauriHost,
} from "../../../bridge";

const LABEL: Record<CapabilityEntry["state"], string> = {
	"not-installed": "未安装",
	unsupported: "不支持验证",
	installed: "待验证",
	verifying: "验证未完成",
	ready: "已验证",
	failed: "验证失败",
	disabled: "已停用",
};

const NOTE: Record<string, string> = {
	"ego-lite": "安装会打开官方下载页。请在本机完成安装后再验证。",
	anysearch: "匿名搜索有请求限额。验证会向 AnySearch 发送一次示例搜索。",
	context7: "安装时请在浏览器中授权。验证会向 Context7 发送一次 React 文档查询。",
	"context-mode": "安装后，请在工具扩展中添加名为 context-mode 的服务。",
	hindsight: "请启动本地服务并在工具扩展中添加名为 hindsight 的服务。",
};

const CHECK: Record<string, string> = {
	installed: "安装检查",
	"tools-available": "工具检查",
	"runtime-loadable": "连接检查",
	"live-test": "只读调用",
};

function message(failure: unknown) {
	const text = failure instanceof Error ? failure.message : String(failure);
	return text.replace(/^([a-z-]+)：/, (prefix, key: string) =>
		CHECK[key] ? `${CHECK[key]}未通过，` : prefix,
	);
}

type Action = "list" | "install" | "verify" | "toggle";
type Operation = { action: Action; id: string; cancel?: () => Promise<void> };

function useCapabilities() {
	const [entries, setEntries] = useState<CapabilityEntry[]>([]);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState<Operation | null>(null);
	const [cancelling, setCancelling] = useState(false);
	const active = useRef<Operation | null>(null);

	const run = useCallback(async (action: Action, id = "", enabled = false) => {
		if (active.current || !isTauriHost) return;
		const op: Operation = { action, id };
		active.current = op;
		setBusy({ action, id });
		setError(null);
		try {
			const result = await (() => {
				switch (action) {
					case "list":
						return capabilityList();
					case "install":
						return capabilityInstall(id, (cancel) => {
							op.cancel = cancel;
						});
					case "verify":
						return capabilityVerify(id);
					case "toggle":
						return capabilitySetEnabled(id, enabled);
				}
			})();
			if (active.current === op) setEntries(result);
		} catch (failure) {
			if (active.current !== op) return;
			setError(message(failure));
			if (action !== "list") {
				// Verification rejects AND persists the failed check. Refresh the
				// row without losing the diagnostic or leaving an obsolete pass.
				try {
					const updated = await capabilityList();
					if (active.current === op) setEntries(updated);
				} catch (refresh) {
					if (active.current === op) {
						setEntries([]);
						setError(`${message(failure)} 刷新失败，${message(refresh)}`);
					}
				}
			} else {
				setEntries([]);
			}
		} finally {
			if (active.current === op) {
				active.current = null;
				setBusy(null);
				setCancelling(false);
			}
		}
	}, []);

	useEffect(() => {
		void run("list");
		return () => {
			const op = active.current;
			active.current = null;
			// The attempt may already have ended when the section closes.
			void op?.cancel?.().catch(() => undefined);
		};
	}, [run]);

	async function cancel() {
		const op = active.current;
		if (!op?.cancel || cancelling) return;
		setCancelling(true);
		try {
			await op.cancel();
		} catch (failure) {
			if (active.current === op) {
				setError(message(failure));
				setCancelling(false);
			}
		}
	}
	return { entries, error, busy, run, cancelling, cancel };
}

export function CapabilitySection() {
	const { entries, error, busy, run, cancelling, cancel } = useCapabilities();
	return (
		<section className="flex flex-col gap-3" aria-label="能力中心">
			<header className="flex items-center justify-between gap-3">
				<div>
					<h3 className="text-sm font-medium">能力中心</h3>
					<p className="text-xs text-muted-foreground">
						只有通过验证的能力才会用于任务提示。启停或重新授权后，请新建会话以加载最新工具。
					</p>
				</div>
				<Button
					variant="ghost"
					size="sm"
					disabled={!isTauriHost || busy !== null}
					onClick={() => void run("list")}
					icon={<RefreshCw className="size-4" aria-hidden />}
				>
					刷新
				</Button>
			</header>
			{error && (
				<p role="alert" className="break-words text-xs text-destructive">
					{error}
				</p>
			)}
			{busy?.action === "list" && (
				<p role="status" className="text-xs">
					正在读取能力…
				</p>
			)}
			{!busy && !error && entries.length === 0 && (
				<p role="status" className="text-xs text-muted-foreground">
					{isTauriHost ? "暂无可用能力。" : "请在桌面应用中管理能力。"}
				</p>
			)}
			<ul className="divide-y divide-border">
				{entries.map((entry) => {
					const installed = entry.state !== "not-installed";
					const on = installed && entry.state !== "disabled";
					const action = busy?.id === entry.id ? busy.action : null;
					const authorizing = action === "install" && entry.id === "context7";
					return (
						<li key={entry.id} className="flex flex-col gap-1 py-3">
							<div className="flex items-center justify-between gap-2">
								<span className="text-sm font-medium">{entry.name}</span>
								<span className="text-xs text-muted-foreground">
									{action === "verify" ? "正在验证…" : LABEL[entry.state]}
								</span>
							</div>
							<p className="text-xs">{entry.summary}</p>
							{NOTE[entry.id] && <p className="text-xs text-muted-foreground">{NOTE[entry.id]}</p>}
							{entry.failure && (
								<p
									className={
										entry.state === "failed"
											? "break-words text-xs text-destructive"
											: "text-xs text-muted-foreground"
									}
								>
									{message(entry.failure)}
								</p>
							)}
							{authorizing && (
								<p role="status" className="text-xs">
									{cancelling ? "正在取消安装…" : "正在请求授权，浏览器授权等待上限为 2 分钟。"}
								</p>
							)}
							{entry.state !== "unsupported" && (
								<div className="flex flex-wrap items-center gap-2 pt-1">
									<Button
										variant="secondary"
										size="sm"
										disabled={busy !== null}
										onClick={() => void run("install", entry.id)}
									>
										{action === "install" ? "安装中…" : installed ? "重新安装" : "安装"}
									</Button>
									{authorizing && (
										<Button size="sm" disabled={cancelling} onClick={() => void cancel()}>
											取消安装
										</Button>
									)}
									<Button
										variant="primary"
										size="sm"
										disabled={busy !== null || !on}
										onClick={() => void run("verify", entry.id)}
									>
										{entry.state === "failed" ? "重试验证" : "验证"}
									</Button>
									{installed && (
										<Switch
											label={`启用 ${entry.name}`}
											checked={on}
											disabled={busy !== null}
											onCheckedChange={(checked) => void run("toggle", entry.id, checked)}
										/>
									)}
								</div>
							)}
						</li>
					);
				})}
			</ul>
		</section>
	);
}
