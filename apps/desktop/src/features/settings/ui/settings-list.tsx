import type { SettingEntry } from "../../../bridge";
import { SettingRow } from "./setting-row";

/**
 * A run of setting rows under one heading.
 *
 * Rendered only when there is something to show: a group whose surface is
 * entirely managed by its own section (appearance, for one) has no curated keys
 * to list, and an empty heading would read as a broken section.
 */
export function SettingsList({
	title,
	advanced = false,
	entries,
	onChanged,
	onError,
}: {
	title: string;
	advanced?: boolean;
	entries: SettingEntry[];
	onChanged: (entry: SettingEntry) => void;
	onError: (message: string | null) => void;
}) {
	if (entries.length === 0) return null;
	return (
		<section className="preference-list">
			<h2 className="mb-1.5 flex items-baseline gap-2 text-sm font-semibold">
				{title}
				<span className="text-2xs font-normal tabular-nums text-muted-foreground">
					{entries.length}
				</span>
			</h2>
			<ul className="divide-y divide-border/60">
				{entries.map((entry) => (
					<SettingRow
						advanced={advanced}
						key={entry.key}
						entry={entry}
						onChanged={onChanged}
						onError={onError}
					/>
				))}
			</ul>
		</section>
	);
}
