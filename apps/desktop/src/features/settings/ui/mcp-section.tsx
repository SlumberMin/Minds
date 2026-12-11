import { Button, Switch } from "@minds/ui";
import { Pencil, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
	isTauriHost,
	type McpServer,
	type McpServerInput,
	type McpSnapshot,
	mcpRemoveServer,
	mcpSetEnabled,
	mcpSnapshot,
	mcpUpsertServer,
} from "../../../bridge";
import { parseArgs, parsePairs, validServerName } from "../model/mcp-form";

/**
 * User-level MCP servers.
 *
 * The config file is OMP's, not ours: writes merge into it and leave every
 * field we do not own alone. The project-level `<cwd>/.omp/mcp.json` is out of
 * scope on purpose — it belongs to the project, so editing it here would reach
 * into a checkout Minds does not own.
 */
export function McpSection() {
	const [snapshot, setSnapshot] = useState<McpSnapshot | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [editing, setEditing] = useState<McpServer | null>(null);
	const [busy, setBusy] = useState(false);

	const load = useCallback(async () => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await mcpSnapshot());
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	}, []);

	// The settings shell loads its own schema in parallel; this section owns
	// its config file and reads it independently of that load.
	useEffect(() => {
		// The browser preview has no shell to read `~/.omp` through.
		if (isTauriHost) void load();
	}, [load]);

	const apply = async (action: () => Promise<McpSnapshot>) => {
		setBusy(true);
		setError(null);
		try {
			setSnapshot(await action());
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	return (
		<section className="border-b border-border px-4 py-4">
			<div className="mb-1.5 flex items-center gap-2">
				<h2 className="text-sm font-semibold">工具扩展</h2>
				<Button
					variant="primary"
					size="sm"
					className="ml-auto"
					disabled={busy || !isTauriHost}
					icon={<Plus className="size-3" aria-hidden="true" />}
					onClick={() => setEditing(EMPTY)}
				>
					添加
				</Button>
				<Button
					variant="ghost"
					size="sm"
					loading={busy}
					loadingLabel="正在刷新"
					disabled={!isTauriHost}
					icon={<RefreshCw className="size-3" aria-hidden="true" />}
					onClick={() => void load()}
				>
					刷新
				</Button>
			</div>
			<p className="mb-2 text-2xs leading-relaxed text-muted-foreground">
				配置保存在本机（{snapshot?.path ?? "~/.omp/agent/mcp.json"}）。Minds 只增改自己写的字段，
				其他工具添加的内容原样保留；项目目录里的 <code>.omp/mcp.json</code> 不受影响。
			</p>
			{error && (
				<p role="alert" className="mb-2 text-2xs text-foreground">
					{error}
				</p>
			)}

			{editing && (
				<ServerForm
					initial={editing}
					busy={busy}
					onCancel={() => setEditing(null)}
					onSave={(input) =>
						void apply(async () => {
							const next = await mcpUpsertServer(input);
							setEditing(null);
							return next;
						})
					}
				/>
			)}

			{snapshot?.servers.length === 0 && (
				<div className="settings-empty" role="status">
					<strong>还没有工具扩展</strong>
					<span>添加一个，AI 就能用它查资料、跑脚本。</span>
				</div>
			)}
			<ul className="divide-y divide-border/60">
				{snapshot?.servers.map((server) => (
					<li key={server.name} className="flex items-center gap-3 py-1.5">
						<div className="min-w-0 flex-1">
							<div className="flex items-baseline gap-2">
								<span className="truncate font-mono text-2xs">{server.name}</span>
								<span className="shrink-0 text-2xs text-muted-foreground">{server.transport}</span>
								{!server.enabled && (
									<span className="shrink-0 text-2xs text-muted-foreground">已禁用</span>
								)}
							</div>
							<p
								className="truncate font-mono text-2xs text-muted-foreground"
								title={server.target}
							>
								{server.target}
							</p>
						</div>
						<div className="flex shrink-0 items-center gap-1.5">
							<Switch
								label="启用"
								checked={server.enabled}
								disabled={busy}
								onCheckedChange={() =>
									void apply(() => mcpSetEnabled(server.name, !server.enabled))
								}
							/>
							<Button
								variant="ghost"
								size="sm"
								disabled={busy}
								aria-label={`编辑 ${server.name}`}
								icon={<Pencil className="size-3" aria-hidden="true" />}
								onClick={() => setEditing(server)}
							>
								编辑
							</Button>
							<Button
								variant="ghost"
								size="sm"
								disabled={busy}
								aria-label={`删除 ${server.name}`}
								icon={<Trash2 className="size-3" aria-hidden="true" />}
								onClick={() => void apply(() => mcpRemoveServer(server.name))}
							>
								删除
							</Button>
						</div>
					</li>
				))}
			</ul>
			<p className="mt-2 text-2xs text-muted-foreground">
				改动会在下一次启动会话时由 AI 引擎读取；当前已连接的会话不会立刻重载配置。
			</p>
		</section>
	);
}

const EMPTY: McpServer = {
	name: "",
	transport: "stdio",
	target: "",
	enabled: true,
};

function ServerForm({
	initial,
	busy,
	onCancel,
	onSave,
}: {
	initial: McpServer;
	busy: boolean;
	onCancel: () => void;
	onSave: (input: McpServerInput) => void;
}) {
	const [name, setName] = useState(initial.name);
	const [transport, setTransport] = useState(
		initial.transport === "http" || initial.transport === "sse" ? initial.transport : "stdio",
	);
	const [target, setTarget] = useState(initial.target);
	const [args, setArgs] = useState("");
	const [env, setEnv] = useState("");

	const valid = validServerName(name.trim()) && target.trim() !== "";
	const nameInvalid = name.trim() !== "" && !validServerName(name.trim());

	return (
		<form
			className="settings-form mb-3"
			onSubmit={(event) => {
				event.preventDefault();
				if (!valid) return;
				onSave({
					name: name.trim(),
					transport,
					target: target.trim(),
					args: transport === "stdio" ? parseArgs(args) : [],
					env: transport === "stdio" ? parsePairs(env) : [],
					headers: [],
					timeoutMs: null,
				});
			}}
		>
			<div className="flex gap-2">
				<label className="flex-1 text-2xs">
					名称
					<input
						value={name}
						disabled={busy}
						placeholder="filesystem"
						aria-invalid={nameInvalid || undefined}
						aria-describedby={nameInvalid ? "mcp-name-error" : undefined}
						className="minds-field mt-0.5 h-7 w-full rounded-md border border-border bg-transparent px-2 font-mono outline-none focus-visible:ring-2 focus-visible:ring-ring aria-invalid:border-destructive"
						onChange={(event) => setName(event.target.value)}
					/>
					{nameInvalid && (
						<span
							id="mcp-name-error"
							role="alert"
							className="minds-shake mt-1 block text-2xs text-destructive"
						>
							名称只能包含字母、数字、.、- 和 _，最多 100 个字符。
						</span>
					)}
				</label>
				<label className="w-32 text-2xs">
					传输
					<select
						value={transport}
						disabled={busy}
						className="mt-0.5 h-7 w-full rounded-md border border-border bg-transparent px-1 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
						onChange={(event) => setTransport(event.target.value)}
					>
						<option value="stdio">stdio</option>
						<option value="http">http</option>
						<option value="sse">sse</option>
					</select>
				</label>
			</div>
			<label className="block text-2xs">
				{transport === "stdio" ? "命令" : "URL"}
				<input
					value={target}
					disabled={busy}
					placeholder={transport === "stdio" ? "npx" : "https://example.test/mcp"}
					className="mt-0.5 h-7 w-full rounded-md border border-border bg-transparent px-2 font-mono outline-none focus-visible:ring-2 focus-visible:ring-ring"
					onChange={(event) => setTarget(event.target.value)}
				/>
			</label>
			{transport === "stdio" && (
				<>
					<label className="block text-2xs">
						参数（每行一个）
						<textarea
							value={args}
							disabled={busy}
							rows={2}
							className="mt-0.5 w-full rounded-md border border-border bg-transparent px-2 py-1 font-mono text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
							onChange={(event) => setArgs(event.target.value)}
						/>
					</label>
					<label className="block text-2xs">
						环境变量（每行 KEY=value）
						<textarea
							value={env}
							disabled={busy}
							rows={2}
							className="mt-0.5 w-full rounded-md border border-border bg-transparent px-2 py-1 font-mono text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
							onChange={(event) => setEnv(event.target.value)}
						/>
					</label>
				</>
			)}
			<div className="flex items-center gap-2">
				<Button type="submit" variant="primary" size="sm" loading={busy} disabled={!valid}>
					保存
				</Button>
				<Button variant="ghost" size="sm" disabled={busy} onClick={onCancel}>
					取消
				</Button>
			</div>
		</form>
	);
}
