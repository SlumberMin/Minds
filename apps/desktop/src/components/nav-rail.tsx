import type { LucideIcon } from "lucide-react";
import { Boxes, FolderTree, MessageSquare } from "lucide-react";

interface NavItem {
	icon: LucideIcon;
	label: string;
}

// Phase 1+ opens these up one by one; see docs/process/migration-plan.md.
const NAV_ITEMS: readonly NavItem[] = [
	{ icon: MessageSquare, label: "对话" },
	{ icon: FolderTree, label: "工作区" },
	{ icon: Boxes, label: "模型" },
];

export function NavRail() {
	return (
		<aside className="glass-nav flex w-56 shrink-0 flex-col border-r border-border">
			<div className="px-5 pt-5 pb-4">
				<div className="text-lg font-semibold tracking-tight">Minds</div>
				<div className="text-2xs text-muted-foreground">One Workspace. Many Minds.</div>
			</div>

			<nav className="flex flex-col gap-0.5 px-3">
				{NAV_ITEMS.map((item) => {
					const Icon = item.icon;
					return (
						<button
							key={item.label}
							type="button"
							disabled
							className="flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm text-muted-foreground disabled:opacity-45"
						>
							<Icon size={16} strokeWidth={1.5} />
							{item.label}
						</button>
					);
				})}
			</nav>

			<div className="mt-auto px-5 pt-3 pb-5">
				<div className="text-2xs text-muted-foreground">Phase 0 · 骨架</div>
			</div>
		</aside>
	);
}
