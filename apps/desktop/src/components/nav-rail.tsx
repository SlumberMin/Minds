import { cn } from "@minds/ui";
import { FolderTree, MessageSquare, Settings } from "lucide-react";

export type View = "conversation" | "workspace" | "settings";

const ITEMS: readonly { view: View; icon: typeof MessageSquare; label: string }[] = [
	{ view: "conversation", icon: MessageSquare, label: "对话" },
	{ view: "workspace", icon: FolderTree, label: "工作区" },
	{ view: "settings", icon: Settings, label: "设置" },
];

interface NavRailProps {
	active: View;
	onSelect: (view: View) => void;
}

/**
 * The 52 px icon rail from design doc §12.1.
 *
 * Anchors only; the command palette is the primary entry point and this is its
 * shortcut list. Labels appear as tooltips, not text, so the rail stays narrow.
 */
export function NavRail({ active, onSelect }: NavRailProps) {
	return (
		<nav
			aria-label="主导航"
			className="minds-glare glass-nav flex w-[52px] shrink-0 flex-col items-center gap-1 border-r border-border py-2"
		>
			{ITEMS.map(({ view, icon: Icon, label }) => {
				const current = view === active;
				return (
					<button
						key={view}
						type="button"
						aria-label={label}
						aria-current={current ? "page" : undefined}
						title={label}
						className={cn(
							"minds-pressable flex size-9 items-center justify-center rounded-md focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
							current
								? "bg-accent text-accent-foreground"
								: "text-muted-foreground hover:bg-accent hover:text-foreground",
						)}
						onClick={() => onSelect(view)}
					>
						<Icon size={18} strokeWidth={1.5} />
					</button>
				);
			})}
		</nav>
	);
}
