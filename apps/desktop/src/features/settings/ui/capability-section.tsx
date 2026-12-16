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
	"ego-lite":
		"安装会下载并运行官方安装脚本：可能弹出系统授权提示（请点「是」），并打开应用引导；完成后点「验证」。",
	anysearch: "安装会添加搜索服务。验证会向 AnySearch 发送一次示例搜索，匿名搜索有次数限制。",
	context7: "安装时请在浏览器中授权。验证会向 Context7 发送一次 React 文档查询。",
	"context-mode": "安装即写入「工具扩展」配置（npx context-mode），随后点「验证」确认服务可用。",
	hindsight: "安装会打开官方说明页。本地服务需要配置 LLM API Key 才能启动，服务运行后再验证。",
};

const PURPOSE: Record<string, string> = {
	"ego-lite": "用浏览器查看和操作网页",
	anysearch: "搜索网页，提取正文",
	context7: "按版本查找开发文档",
	"context-mode": "从长篇工具结果中查找片段",
	hindsight: "在不同对话间记住偏好和项目信息",
	openui: "用图表和表单展示结果",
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

export function useCapabilities() {
	const [entries, setEntries] = useState<CapabilityEntry[]>([]);
	const [attempted, setAttempted] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState<Operation | null>(null);
	const [cancelling, setCancelling] = useState(false);
	const active = useRef<Operation | null>(null);

	const run = useCallback(async (action: Action, id = "", enabled = false) => {
		if (active.current || !isTauriHost) return;
		if (action !== "list") setAttempted(true);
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
	return { entries, error, busy, run, cancelling, cancel, attempted };
}

export function CapabilitySection() {
	const model = useCapabilities();
	return <CapabilityPanel model={model} />;
}

type CapabilityModel = ReturnType<typeof useCapabilities>;

export function CapabilityPanel({
	model,
	setup = false,
}: {
	model: CapabilityModel;
	setup?: boolean;
}) {
	const { entries, error, busy, run } = model;
	return (
		<section className="flex flex-col gap-3" aria-label="能力中心">
			<header className="flex items-center justify-between gap-3">
				<div>
					{!setup && <h3 className="text-sm font-medium">能力中心</h3>}
					<p className="text-xs text-muted-foreground">
						{setup
							? "勾选只会展开说明。你可以逐项安装，再单独验证。"
							: "只有通过验证的能力才会用于任务提示。启停或重新授权后，请新建会话以加载最新工具。"}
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
				{entries.map((entry) => (
					<CapabilityRow key={entry.id} entry={entry} model={model} setup={setup} />
				))}
			</ul>
		</section>
	);
}

function CapabilityRow({
	entry,
	model,
	setup,
}: {
	entry: CapabilityEntry;
	model: CapabilityModel;
	setup: boolean;
}) {
	const [selected, setSelected] = useState(false);
	const { busy, run, cancelling, cancel } = model;
	const { id, state, name } = entry;
	const installed = state !== "not-installed";
	const on = installed && state !== "disabled";
	const action = busy?.id === id ? busy.action : null;
	const authorizing = action === "install" && id === "context7";
	const selectable = state !== "unsupported" && state !== "ready" && state !== "disabled";
	const expanded = !setup || (selectable && selected);
	const status = action === "verify" ? "正在验证…" : LABEL[state];

	return (
		<li
			className={setup ? "flex flex-col gap-2 py-1.5" : "flex flex-col gap-1 py-3"}
			aria-label={name}
		>
			{setup ? (
				<label className="flex items-center gap-3 rounded-md py-1 has-enabled:cursor-pointer has-enabled:hover:bg-accent has-enabled:active:bg-muted">
					<input
						type="checkbox"
						aria-label={`选择 ${name}`}
						className="size-3.5 shrink-0 accent-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
						checked={state === "ready" || expanded}
						disabled={!selectable || busy !== null}
						onChange={(event) => setSelected(event.currentTarget.checked)}
					/>
					<span className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-2 wrap-anywhere">
						<span className="text-sm font-medium">{name}</span>
						<span className="text-xs text-muted-foreground">{PURPOSE[id] ?? entry.summary}</span>
					</span>
					<span className="shrink-0 text-xs text-muted-foreground" aria-live="polite">
						{status}
					</span>
				</label>
			) : (
				<>
					<div className="flex items-center justify-between gap-2">
						<span className="text-sm font-medium">{name}</span>
						<span className="text-xs text-muted-foreground">{status}</span>
					</div>
					<p className="text-xs">{entry.summary}</p>
				</>
			)}
			{expanded && NOTE[id] && <p className="text-xs text-muted-foreground">{NOTE[id]}</p>}
			{entry.failure && (
				<p
					className={
						state === "failed"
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
			{expanded && state !== "unsupported" && (
				<div className="flex flex-wrap items-center gap-2 pt-1">
					{(!setup || !installed) && (
						<Button size="sm" disabled={busy !== null} onClick={() => void run("install", id)}>
							{action === "install" ? "安装中…" : installed ? "重新安装" : "安装"}
						</Button>
					)}
					{authorizing && (
						<Button size="sm" disabled={cancelling} onClick={() => void cancel()}>
							取消安装
						</Button>
					)}
					{(!setup || installed) && (
						<Button
							variant={setup ? "secondary" : "primary"}
							size="sm"
							disabled={busy !== null || !on}
							onClick={() => void run("verify", id)}
						>
							{state === "failed" ? "重试验证" : "验证"}
						</Button>
					)}
					{!setup && installed && (
						<Switch
							label={`启用 ${name}`}
							checked={on}
							disabled={busy !== null}
							onCheckedChange={(checked) => void run("toggle", id, checked)}
						/>
					)}
				</div>
			)}
		</li>
	);
}
