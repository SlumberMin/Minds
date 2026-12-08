import { cn } from "@minds/ui";
import { Command, FolderTree, MessageSquare, Settings } from "lucide-react";

export type View = "conversation" | "workspace" | "settings";

const ITEMS: readonly {
	view: View;
	icon: typeof MessageSquare;
	label: string;
	shortcut: string;
}[] = [
	{ view: "conversation", icon: MessageSquare, label: "对话", shortcut: "Ctrl 1" },
	{ view: "workspace", icon: FolderTree, label: "工作区", shortcut: "Ctrl 2" },
];

interface NavRailProps {
	active: View;
	onSelect: (view: View) => void;
	/** Opens the command palette, the rail's top anchor. */
	onOpenPalette: () => void;
}

/**
 * The 52 px icon rail from design doc §4.3.
 *
 * Anchors only: the palette is the primary entry point, and the rail is its
 * shortcut list. Labels appear as tooltips, not text, so the rail stays narrow.
 * The selected item is marked by surface brightness and a 1px outline rather
 * than a coloured fill, so the rail never competes with the transcript.
 */
export function NavRail({ active, onSelect, onOpenPalette }: NavRailProps) {
	return (
		<nav
			aria-label="主导航"
			className="flex w-[52px] shrink-0 flex-col items-center gap-1 border-r border-border bg-background py-2"
		>
			<button
				type="button"
				aria-label="打开命令面板"
				title="命令面板（Ctrl K）"
				className="minds-pressable flex size-9 items-center justify-center rounded-md border border-transparent text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={onOpenPalette}
			>
				<Command size={16} strokeWidth={1.5} />
			</button>

			<span aria-hidden="true" className="my-1 h-px w-5 bg-border" />

			{ITEMS.map(({ view, icon: Icon, label, shortcut }) => {
				const current = view === active;
				return (
					<button
						key={view}
						type="button"
						aria-label={label}
						aria-current={current ? "page" : undefined}
						title={`${label}（${shortcut}）`}
						className={cn(
							"minds-pressable flex size-9 items-center justify-center rounded-md border focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
							current
								? "border-border bg-accent text-accent-foreground"
								: "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground",
						)}
						onClick={() => onSelect(view)}
					>
						<Icon size={16} strokeWidth={1.5} />
					</button>
				);
			})}

			<button
				type="button"
				aria-label="设置"
				aria-current={active === "settings" ? "page" : undefined}
				title="设置（Ctrl ,）"
				className={cn(
					"minds-pressable mt-auto flex size-9 items-center justify-center rounded-md border focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
					active === "settings"
						? "border-border bg-accent text-accent-foreground"
						: "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground",
				)}
				onClick={() => onSelect("settings")}
			>
				<Settings size={16} strokeWidth={1.5} />
			</button>
		</nav>
	);
}
