import { commandLabel, type rankSlashCommands } from "../model/slash-commands";
import { slashLabel } from "../model/slash-labels";

type Match = ReturnType<typeof rankSlashCommands>[number];

/** The slash-command list shown above the textarea while a command is typed. */
export function ComposerSlashMenu({
	matches,
	highlighted,
	onHighlight,
	onChoose,
}: {
	matches: readonly Match[];
	highlighted: number;
	onHighlight: (index: number) => void;
	onChoose: (name: string) => void;
}) {
	if (matches.length === 0) return null;
	return (
		<div
			role="listbox"
			aria-label="可用命令"
			tabIndex={-1}
			className="minds-enter mb-1.5 max-h-56 overflow-y-auto rounded-lg border border-border bg-card p-1"
		>
			{matches.map((match, index) => {
				const active = index === highlighted;
				const label = slashLabel(match.command.name);
				return (
					<div key={match.command.name}>
						<button
							type="button"
							role="option"
							aria-selected={active}
							className={
								active
									? "minds-menu-item flex w-full items-baseline gap-2 rounded-md bg-accent px-2.5 py-1.5 text-left"
									: "minds-menu-item flex w-full items-baseline gap-2 rounded-md px-2.5 py-1.5 text-left hover:bg-accent/60"
							}
							onMouseEnter={() => onHighlight(index)}
							onClick={() => onChoose(match.command.name)}
						>
							<span className="shrink-0 font-mono text-2xs text-primary">
								{commandLabel(match.command)}
							</span>
							{label && <span className="shrink-0 text-2xs text-foreground">{label}</span>}
							{match.command.description && (
								<span className="min-w-0 flex-1 truncate text-2xs text-muted-foreground">
									{match.command.description}
								</span>
							)}
							{active && (
								<kbd className="ml-auto shrink-0 font-mono text-2xs text-muted-foreground">Tab</kbd>
							)}
						</button>
					</div>
				);
			})}
		</div>
	);
}
