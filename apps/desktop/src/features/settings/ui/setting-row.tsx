import { useState } from "react";
import { type SettingEntry, setSetting } from "../../../bridge";
import { hintFor, labelFor } from "../model/curated";
import { displayValue, editorFor } from "../model/settings-model";

/** A setting value as editable text. */
function asText(value: unknown): string {
	if (value === null || value === undefined) return "";
	if (typeof value === "string") return value;
	if (typeof value === "number" || typeof value === "boolean") return String(value);
	return JSON.stringify(value);
}

/** The value the runtime will hold after a successful write. */
function asValue(entry: SettingEntry, text: string): unknown {
	if (entry.kind === "boolean") return text === "true";
	if (entry.kind === "number") {
		const parsed = Number(text);
		return Number.isFinite(parsed) ? parsed : entry.value;
	}
	return text;
}

/**
 * One runtime setting, with the control its type allows.
 *
 * A write goes through `omp config set` and the row only advances once the CLI
 * accepted it, so the list never shows a value the runtime did not take. A
 * failed write puts the row back to what the runtime still has and reports why.
 */
export function SettingRow({
	entry,
	onChanged,
	onError,
}: {
	entry: SettingEntry;
	onChanged: (entry: SettingEntry) => void;
	onError: (message: string | null) => void;
}) {
	const control = editorFor(entry);
	const [editing, setEditing] = useState<string>(() => asText(entry.value));
	const [saving, setSaving] = useState(false);

	const commit = async (value: string): Promise<void> => {
		setSaving(true);
		onError(null);
		try {
			await setSetting(entry.key, value);
			onChanged({ ...entry, value: asValue(entry, value) });
		} catch (failure) {
			onError(failure instanceof Error ? failure.message : String(failure));
			// Put the row back to what the runtime still has.
			setEditing(asText(entry.value));
		} finally {
			setSaving(false);
		}
	};

	return (
		<li className="flex items-center gap-3 py-1.5">
			<div className="min-w-0 flex-1">
				<div className="flex items-baseline gap-2">
					<p className="truncate text-2xs">{labelFor(entry.key) ?? entry.key}</p>
					{/* The raw key stays visible for anything the user might search for
					    in the runtime's own docs. */}
					{labelFor(entry.key) && (
						<span className="truncate font-mono text-2xs text-muted-foreground">{entry.key}</span>
					)}
					{entry.source === "user" && (
						<span
							className="shrink-0 text-2xs text-muted-foreground"
							title="你在 config.yml 里设置过"
						>
							已改
						</span>
					)}
				</div>
				{(hintFor(entry.key) ?? entry.description) && (
					<p className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-muted-foreground">
						{hintFor(entry.key) ?? entry.description}
					</p>
				)}
			</div>
			<div className="flex w-56 shrink-0 items-center justify-end gap-1.5">
				{control === "boolean" ? (
					<button
						type="button"
						aria-pressed={entry.value === true}
						disabled={saving}
						className={
							entry.value === true
								? "rounded-md bg-primary px-2 py-0.5 text-2xs text-primary-foreground"
								: "rounded-md border border-border px-2 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						}
						onClick={() => void commit(entry.value === true ? "false" : "true")}
					>
						{displayValue(entry)}
					</button>
				) : control === "enum" ? (
					<select
						value={String(entry.value ?? "")}
						disabled={saving}
						className="h-6 max-w-full rounded-md border border-border bg-transparent px-1 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
						onChange={(event) => void commit(event.target.value)}
					>
						{/* A value the runtime has but the recovered choices lack stays
						    selectable rather than being silently dropped. */}
						{!entry.choices?.includes(String(entry.value ?? "")) && entry.value !== null && (
							<option value={String(entry.value)}>{String(entry.value)}</option>
						)}
						{entry.choices?.map((choice) => (
							<option key={choice} value={choice}>
								{choice}
							</option>
						))}
					</select>
				) : control === null ? (
					<span className="truncate text-2xs text-muted-foreground">{displayValue(entry)}</span>
				) : (
					<form
						className="flex items-center gap-1"
						onSubmit={(event) => {
							event.preventDefault();
							void commit(editing);
						}}
					>
						<input
							value={editing}
							disabled={saving}
							className="h-6 w-32 rounded-md border border-border bg-transparent px-1.5 font-mono text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
							onChange={(event) => setEditing(event.target.value)}
						/>
						<button
							type="submit"
							disabled={saving || editing === asText(entry.value)}
							className="rounded-md border border-border px-1.5 py-0.5 text-2xs hover:bg-accent disabled:opacity-40"
						>
							保存
						</button>
					</form>
				)}
			</div>
		</li>
	);
}
