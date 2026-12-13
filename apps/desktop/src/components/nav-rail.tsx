import { cn } from "@minds/ui";
import { Activity, Folders, LayoutGrid, Plus, Settings, Wrench } from "lucide-react";
import type { ReactNode } from "react";
import mindsIcon from "../../src-tauri/icons/icon.png";
import { AgentDock } from "../features/expression/ui/agent-dock";

export type View = "conversation" | "workspace" | "traces" | "tools" | "settings";

const ITEMS = [
	{ view: "conversation", icon: LayoutGrid, label: "工作台", shortcut: "Ctrl/Cmd+1" },
	{ view: "workspace", icon: Folders, label: "工作区文件", shortcut: "Ctrl/Cmd+2" },
	{ view: "traces", icon: Activity, label: "追踪", shortcut: "Ctrl/Cmd+3" },
	{ view: "tools", icon: Wrench, label: "工具", shortcut: "Ctrl/Cmd+4" },
	{ view: "settings", icon: Settings, label: "设置", shortcut: "Ctrl/Cmd+," },
] as const;

export function NavRail({
	active,
	onSelect,
	onNewTask,
	ready,
	expanded,
	width,
	children,
}: {
	active: View;
	onSelect: (view: View) => void;
	onNewTask: () => void;
	ready: boolean;
	expanded: boolean;
	width: number;
	children?: ReactNode;
}) {
	return (
		<aside
			className="workbench-sidebar"
			data-expanded={expanded}
			style={expanded ? { width } : undefined}
		>
			<div className="workbench-brand">
				{(expanded || !ready) && (
					<img src={mindsIcon} width="30" height="30" alt={expanded ? "" : "Minds"} />
				)}
				{expanded && <span>Minds</span>}
				{ready && (
					<span className={expanded ? "ml-auto" : undefined}>
						<AgentDock />
					</span>
				)}
			</div>
			{ready && (
				<>
					<div className="workbench-sidebar-top">
						<button
							type="button"
							className="workbench-new minds-pressable minds-glare"
							aria-label="新建任务"
							title="新建任务（Ctrl/Cmd+N）"
							onClick={onNewTask}
						>
							<Plus size={18} strokeWidth={1.8} aria-hidden="true" />
							{expanded && <span>新建任务</span>}
						</button>
						<nav className="workbench-navigation" aria-label="主导航">
							{ITEMS.map(({ view, icon: Icon, label, shortcut }) => (
								<button
									key={view}
									type="button"
									aria-label={label}
									aria-current={active === view ? "page" : undefined}
									title={`${label}（${shortcut}）`}
									className={cn("workbench-nav-item", active === view && "is-current")}
									onClick={() => onSelect(view)}
								>
									<Icon size={19} strokeWidth={1.65} aria-hidden="true" />
									{expanded && <span>{label}</span>}
								</button>
							))}
						</nav>
					</div>
					{expanded && children}
				</>
			)}
		</aside>
	);
}
