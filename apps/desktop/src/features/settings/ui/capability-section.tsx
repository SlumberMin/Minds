import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { type CapabilityEntry, isTauriHost } from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { sessionIdle } from "../../conversation/model/session-idle";
import { useApprovalStatus } from "../model/approval-policy-status";
import { useApprovalPolicyStore } from "../model/approval-policy-store";
import { message, useCapabilities } from "../model/use-capabilities";

export { useCapabilities };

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
		"Windows 自动下载安装并校验官方包，系统授权和应用引导由你完成。其他平台请先安装 ego-browser 并加入 PATH。已安装时只检测。",
	anysearch: "自动配置并验证。验证会向 AnySearch 发送一次示例搜索，匿名搜索有次数限制。",
	context7: "仅授权需要浏览器。授权后会自动配置并向 Context7 发送一次 React 文档查询。",
	"context-mode":
		"自动配置并验证。需要 Node.js 24.15 或更高版本和 npm。首次使用会获取固定版本，并读取工具统计。",
	hindsight:
		"需手动部署，服务需要持续运行并自行管理模型密钥。设置环境变量 HINDSIGHT_API_LLM_API_KEY，运行 uvx --from hindsight-api hindsight-local-mcp，保持服务运行。点击「检测并连接」验证本机 8888 端口的默认记忆库。验证只读取一条记录，不写入。",
	openui: "暂不支持安装，当前版本没有可用的验证接口。",
};

const PURPOSE: Record<string, string> = {
	"ego-lite": "用浏览器查看和操作网页",
	anysearch: "搜索网页，提取正文",
	context7: "按版本查找开发文档",
	"context-mode": "从长篇工具结果中查找片段",
	hindsight: "在不同对话间记住偏好和项目信息",
	openui: "用图表和表单展示结果",
};

function ReloadTools() {
	const session = useConversationStore((s) => s.sessionId);
	if (!session) return <p className="text-xs text-muted-foreground">新对话会自动加载变更。</p>;
	return <ReloadSession key={session} />;
}

function ReloadSession() {
	const saved = useApprovalPolicyStore((s) => s.policy.mode);
	const permissions = useApprovalStatus(saved);
	const blocked =
		permissions.pending || permissions.loading || permissions.saving || !!permissions.problem;
	const idle = useConversationStore(sessionIdle);
	const reconnect = useConversationStore((s) => s.reconnect);
	const [requested, setRequested] = useState(false);
	return (
		<div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
			<span>
				{permissions.pending
					? "请先到操作权限确认当前对话的模式，再重新连接。"
					: requested
						? "已请求重新连接，连接结果请查看当前对话。"
						: "新对话会加载变更。当前对话可在空闲时重新连接。"}
			</span>
			<Button
				variant="secondary"
				size="sm"
				disabled={!idle || blocked}
				onClick={() => setRequested(reconnect())}
			>
				重新连接当前对话
			</Button>
		</div>
	);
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
	const { entries, error, busy, run, results } = model;
	const [selected, setSelected] = useState<string[]>([]);
	const targets = entries.filter(
		({ id, state }) =>
			selected.includes(id) && !["disabled", "unsupported", "ready"].includes(state),
	);
	const failures = results.filter((item) => item.failed).length;
	return (
		<section className="flex flex-col gap-3" aria-label="能力中心">
			<header className="flex items-center justify-between gap-3">
				<div>
					{!setup && <h3 className="text-sm font-medium">能力中心</h3>}
					<p className="text-xs text-muted-foreground">
						{setup
							? "勾选所需能力，可一起安装并验证。未选择的项目不会更改。"
							: "只有通过验证的能力才会用于任务提示。安装后自动验证，失败时可单独重试。"}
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
			{setup && targets.length > 0 && (
				<Button size="sm" disabled={!!busy} onClick={() => void model.batch(targets)}>
					安装并验证所选能力（{targets.length}）
				</Button>
			)}
			{!busy && results.length > 1 && (
				<div role="status" className="space-y-1 text-xs text-muted-foreground">
					<p>
						已验证 {results.length - failures} 项，失败 {failures} 项。
					</p>
					{results.map(({ id, detail, failed }) => (
						<p key={id} className={failed ? "text-destructive wrap-anywhere" : undefined}>
							{entries.find((entry) => entry.id === id)?.name ?? id} · {detail}
						</p>
					))}
				</div>
			)}
			{!setup && model.changed && !busy && <ReloadTools key={results.map((r) => r.id).join(",")} />}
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
					<CapabilityRow
						key={entry.id}
						entry={entry}
						model={model}
						setup={setup}
						selected={selected.includes(entry.id)}
						onSelect={(checked) =>
							setSelected((prev) =>
								checked ? [...prev, entry.id] : prev.filter((id) => id !== entry.id),
							)
						}
					/>
				))}
			</ul>
		</section>
	);
}

function CapabilityRow({
	entry,
	model,
	setup,
	selected,
	onSelect,
}: {
	selected: boolean;
	onSelect: (checked: boolean) => void;
	entry: CapabilityEntry;
	model: CapabilityModel;
	setup: boolean;
}) {
	const { busy, run, cancelling, cancel } = model;
	const { id, state, name } = entry;
	const installed = state !== "not-installed";
	const on = installed && state !== "disabled";
	const action = busy?.id === id ? busy.action : null;
	const authorizing = action === "install" && id === "context7";
	const selectable = state !== "unsupported" && state !== "ready" && state !== "disabled";
	const expanded = !setup || (selectable && selected);
	const status =
		action === "verify"
			? "正在验证…"
			: authorizing
				? "授权并验证中…"
				: action === "install"
					? id === "ego-lite"
						? "安装并验证中…"
						: "配置并验证中…"
					: LABEL[state];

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
						onChange={(event) => onSelect(event.currentTarget.checked)}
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
					{(!setup || !installed || state === "failed") && (
						<Button size="sm" disabled={busy !== null} onClick={() => void run("install", id)}>
							{action === "install"
								? "安装中…"
								: id === "hindsight"
									? "检测并连接"
									: installed
										? "重新安装"
										: "安装"}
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
