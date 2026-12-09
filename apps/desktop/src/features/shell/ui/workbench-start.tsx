import { Button } from "@minds/ui";
import {
	ArrowDownLeft,
	ArrowRight,
	FolderOpen,
	GitBranch,
	ListTodo,
	ScanSearch,
} from "lucide-react";
import { isTauriHost } from "../../../bridge";
import { useComposerDraftStore } from "../../conversation/model/composer-draft.store";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";

const TASKS = [
	{
		icon: ScanSearch,
		label: "了解项目",
		hint: "定位入口与关键目录",
		draft: "请梳理这个项目的入口、目录与本地启动方式。先阅读，再给出结论。",
	},
	{
		icon: GitBranch,
		label: "审阅改动",
		hint: "查看差异与待验证项",
		draft: "请审阅这个项目的当前 Git 改动，列出重要问题与需要运行的检查。",
	},
	{
		icon: ListTodo,
		label: "制定计划",
		hint: "整理下一步与验收",
		draft: "请帮我把任务拆成可验证的步骤，并列出验收条件：",
	},
] as const;

export function WorkbenchStart({
	workspaceName,
	onPickFolder,
	onStartInWorkspace,
	onOpenConnections,
}: {
	workspaceName: string | null;
	onPickFolder: () => void;
	onStartInWorkspace: (id: string) => void;
	onOpenConnections: () => void;
}) {
	const sessionId = useConversationStore((state) => state.sessionId);
	const cwd = useConversationStore((state) => state.cwd);
	const phase = useConversationStore((state) => state.phase);
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const activeId = useWorkspaceStore((state) => state.activeId);
	const error = useWorkspaceStore((state) => state.error);
	const recent = workspaces.find((workspace) => workspace.id === activeId) ?? workspaces[0];

	function insertPrompt(draft: string) {
		const store = useComposerDraftStore.getState();
		const key = sessionId ?? "";
		const previous = store.drafts[key] ?? "";
		store.setDraft(key, previous.trim() ? `${previous}\n${draft}` : draft);
		document.getElementById("conversation-input")?.focus();
	}

	return (
		<div className="workbench-reveal contents">
			<header className="workbench-intro">
				<div className="workbench-location">
					{workspaceName ? <FolderOpen size={16} aria-hidden="true" /> : null}
					<span className="truncate" title={workspaceName ?? undefined}>
						{workspaceName ?? "工作台"}
					</span>
				</div>
				<h1>{workspaceName ? "继续这个项目" : recent ? "回到最近的项目" : "先打开一个项目"}</h1>
				<p>
					{workspaceName
						? "描述你想完成的事，或从下面选一个起点。"
						: "选择一个文件夹，让任务在你的项目里进行。"}
				</p>
			</header>
			{!workspaceName && (
				<section className="workbench-project" aria-label="选择任务工作区">
					<span className="workbench-project-icon">
						<FolderOpen size={23} strokeWidth={1.6} aria-hidden="true" />
					</span>
					<div className="min-w-0 flex-1">
						<h2 className="truncate" title={recent?.name}>
							{recent ? recent.name : "打开工作区"}
						</h2>
						<p>{recent ? "在此项目中开始一个新任务" : "使用本地项目的文件和上下文"}</p>
					</div>
					{recent ? (
						<>
							<Button size="lg" variant="ghost" className="min-h-9" onClick={onPickFolder}>
								其他文件夹
							</Button>
							<Button
								size="lg"
								variant="primary"
								className="min-h-9"
								icon={<ArrowRight size={15} aria-hidden="true" />}
								onClick={() => onStartInWorkspace(recent.id)}
							>
								在此开始
							</Button>
						</>
					) : (
						<Button
							size="lg"
							variant="primary"
							className="min-h-9 px-3.5"
							icon={<ArrowRight size={15} aria-hidden="true" />}
							disabled={!isTauriHost}
							onClick={onPickFolder}
						>
							选择文件夹
						</Button>
					)}
				</section>
			)}
			{error && (
				<p className="text-sm text-destructive" role="alert">
					{error}
				</p>
			)}
			{workspaceName && cwd && (
				<section className="workbench-starters workbench-starters-compact" aria-label="任务建议">
					{TASKS.map(({ icon: Icon, label, hint, draft }) => (
						<button key={label} type="button" onClick={() => insertPrompt(draft)}>
							<Icon size={17} strokeWidth={1.65} aria-hidden="true" />
							<span>
								<strong>{label}</strong>
								<small>{hint}</small>
							</span>
							<ArrowDownLeft size={14} aria-hidden="true" />
						</button>
					))}
				</section>
			)}
			{!isTauriHost && (
				<div className="workbench-preview">
					<span>浏览器预览使用演示引擎。</span>
					<Button variant="ghost" onClick={() => insertPrompt("请演示如何审阅项目中的改动。")}>
						填入示例任务
					</Button>
				</div>
			)}
			{isTauriHost && phase === "failed" && (
				<Button variant="ghost" className="self-start" onClick={onOpenConnections}>
					打开模型与连接
				</Button>
			)}
		</div>
	);
}
