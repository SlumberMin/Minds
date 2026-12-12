import { Button, Switch } from "@minds/ui";
import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
	type CapabilityEntry,
	capabilityInstall,
	capabilityList,
	capabilitySetEnabled,
	capabilityVerify,
	isTauriHost,
} from "../../../bridge";

const LABEL: Record<CapabilityEntry["state"], string> = {
	installed: "已安装，未验证",
	verifying: "验证中",
	ready: "Ready",
	failed: "验证失败",
	disabled: "未启用",
};

const NOTE: Record<string, string> = {
	"ego-lite": "Windows Beta · 本地运行 · 点击安装会打开官方下载页，安装后点验证",
	anysearch: "远程 MCP · 匿名可用（限流）· 官方地址 api.anysearch.com/mcp",
	context7: "远程 MCP · OAuth 授权 · 安装时打开浏览器授权",
	"context-mode": "本地 MCP · 压缩工具输出 · 需 Node.js · npm install -g context-mode",
	hindsight: "本地/远程 MCP · 长期记忆 · 需 Docker 或 pip · localhost:8888",
	openui: "前端组件 · Generative UI · npm install @openuidev/react-lang",
};

/**
 * Capability center (ADR-0030). A capability is injected into the agent's
 * prompt only when every check passed for real; installing alone is never
 * shown as Ready. New sessions pick up the change.
 */
export function CapabilitySection() {
	const [entries, setEntries] = useState<CapabilityEntry[]>([]);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState<string | null>(null);

	const run = useCallback(async (key: string, action: () => Promise<CapabilityEntry[]>) => {
		setBusy(key);
		setError(null);
		try {
			setEntries(await action());
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(null);
		}
	}, []);

	useEffect(() => {
		if (isTauriHost) void run("list", capabilityList);
	}, [run]);

	return (
		<section className="flex flex-col gap-3" aria-label="能力中心">
			<header className="flex items-center justify-between">
				<div>
					<h3 className="text-sm font-medium">能力中心</h3>
					<p className="text-xs text-muted-foreground">
						通过全部验证的能力会写入新会话的系统提示词，Agent 会在适用时优先使用。
					</p>
				</div>
				<Button
					variant="ghost"
					size="sm"
					disabled={busy !== null}
					onClick={() => void run("list", capabilityList)}
				>
					<RefreshCw className="size-4" aria-hidden />
					刷新
				</Button>
			</header>
			{error && (
				<p role="alert" className="text-xs text-destructive">
					{error}
				</p>
			)}
			<ul className="flex flex-col gap-2">
				{entries.map((entry) => {
					const installed = entry.state !== "disabled" || entry.passed.length > 0;
					return (
						<li key={entry.id} className="flex flex-col gap-1 rounded-md border border-border p-3">
							<div className="flex items-center justify-between gap-2">
								<span className="text-sm font-medium">{entry.name}</span>
								<span className="text-xs text-muted-foreground">{LABEL[entry.state]}</span>
							</div>
							<p className="text-xs">{entry.summary}</p>
							{NOTE[entry.id] && <p className="text-xs text-muted-foreground">{NOTE[entry.id]}</p>}
							{entry.failure && <p className="text-xs text-destructive">{entry.failure}</p>}
							<div className="flex items-center gap-2 pt-1">
								<Button
									variant="secondary"
									size="sm"
									disabled={busy !== null}
									onClick={() => void run(entry.id, () => capabilityInstall(entry.id))}
								>
									安装
								</Button>
								<Button
									variant="primary"
									size="sm"
									disabled={busy !== null || entry.state === "disabled"}
									onClick={() => void run(entry.id, () => capabilityVerify(entry.id))}
								>
									{busy === entry.id ? "验证中…" : "验证"}
								</Button>
								{installed && (
									<Switch
										label={`启用 ${entry.name}`}
										checked={entry.state !== "disabled"}
										disabled={busy !== null}
										onCheckedChange={(on: boolean) =>
											void run(entry.id, () => capabilitySetEnabled(entry.id, on))
										}
									/>
								)}
							</div>
						</li>
					);
				})}
			</ul>
		</section>
	);
}
