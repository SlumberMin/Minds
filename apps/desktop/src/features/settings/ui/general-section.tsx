import { Button } from "@minds/ui";
import { useEffect } from "react";
import { isTauriHost } from "../../../bridge";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";

/**
 * The shortcuts the shell actually listens for.
 *
 * A table that lists a key nothing handles is worse than no table, so this is
 * the same list `App` binds — including the sidebar toggle, which predates the
 * redesign and is still the only way to fold the session list from the keyboard.
 */
const SHORTCUTS: ReadonlyArray<{ keys: string; action: string }> = [
	{ keys: "Ctrl/Cmd+K", action: "命令面板" },
	{ keys: "Ctrl/Cmd+N", action: "新建对话" },
	{ keys: "Ctrl/Cmd+J", action: "聚焦输入框" },
	{ keys: "Ctrl/Cmd+B", action: "折叠或展开会话侧栏" },
	{ keys: "Ctrl/Cmd+,", action: "打开设置" },
	{ keys: "Ctrl/Cmd+1 / 2 / 3", action: "对话 / 工作区 / 设置" },
	{ keys: "Enter", action: "发送" },
	{ keys: "Shift+Enter", action: "换行" },
	{ keys: "Esc", action: "关闭浮层 / 中止运行" },
];

/**
 * What a launch does, and which folder the workspace falls back to.
 *
 * The fallback is a default, never a preference: a folder the user opened by
 * hand stays open, so this only decides what the workspace shows when a
 * conversation runs outside every open folder.
 */
export function GeneralSection() {
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const defaultId = useWorkspaceStore((state) => state.defaultId);
	const error = useWorkspaceStore((state) => state.error);
	const load = useWorkspaceStore((state) => state.load);
	const addPicked = useWorkspaceStore((state) => state.addPicked);
	const setDefault = useWorkspaceStore((state) => state.setDefault);

	useEffect(() => {
		void load();
	}, [load]);

	return (
		<>
			<section className="border-b border-border px-4 py-4" aria-label="默认工作区">
				<h2 className="mb-1.5 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					默认工作区
				</h2>
				<p className="max-w-2xl text-2xs leading-relaxed text-muted-foreground">
					对话不在任何已打开的文件夹里运行时，工作区显示这个文件夹。你自己打开的文件夹不会被它覆盖。
				</p>
				<div className="mt-2 flex flex-wrap items-center gap-2">
					<select
						aria-label="默认工作区"
						value={defaultId ?? ""}
						disabled={!isTauriHost}
						className="h-7 max-w-64 rounded-md border border-border bg-transparent px-1.5 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40"
						onChange={(event) => setDefault(event.target.value === "" ? null : event.target.value)}
					>
						<option value="">不设置</option>
						{workspaces.map((workspace) => (
							<option key={workspace.id} value={workspace.id}>
								{workspace.name}
							</option>
						))}
					</select>
					<Button
						variant="ghost"
						size="sm"
						disabled={!isTauriHost}
						title={isTauriHost ? undefined : "浏览器预览没有文件对话框"}
						onClick={() => void addPicked()}
					>
						打开文件夹…
					</Button>
				</div>
				{error && (
					<p role="alert" className="mt-1.5 text-2xs">
						{error}
					</p>
				)}
				{!isTauriHost && (
					<p className="mt-1.5 text-2xs text-muted-foreground">浏览器预览没有已打开的文件夹。</p>
				)}
			</section>

			<section className="border-b border-border px-4 py-4" aria-label="启动">
				<h2 className="mb-1.5 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					启动
				</h2>
				<p className="max-w-2xl text-2xs leading-relaxed text-muted-foreground">
					启动时先恢复上次的对话；没有可恢复的对话就新建一个。
				</p>
			</section>

			<section className="border-b border-border px-4 py-4" aria-label="快捷键">
				<h2 className="mb-1.5 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					快捷键
				</h2>
				<table className="w-full max-w-xl border-collapse text-2xs">
					<tbody>
						{SHORTCUTS.map((row) => (
							<tr key={row.keys} className="border-b border-border/60 last:border-b-0">
								<th scope="row" className="py-1 text-left font-normal">
									{row.action}
								</th>
								<td className="py-1 text-right">
									<kbd className="rounded border border-border px-1 py-0.5 font-mono">
										{row.keys}
									</kbd>
								</td>
							</tr>
						))}
					</tbody>
				</table>
			</section>
		</>
	);
}
