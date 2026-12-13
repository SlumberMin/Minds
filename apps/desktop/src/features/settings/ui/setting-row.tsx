import { Switch } from "@minds/ui";
import { Check, Pencil, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type SettingEntry, setSetting } from "../../../bridge";
import { hintFor, labelFor } from "../model/curated";
import {
	initialText,
	numberIssue,
	optionLabel,
	settingChoices,
	settingSummary,
} from "../model/setting-editor";
import { editorFor } from "../model/settings-model";
import "./setting-row.css";

export function SettingRow({
	entry,
	onChanged,
	onError,
	advanced = false,
}: {
	entry: SettingEntry;
	onChanged: (entry: SettingEntry) => void;
	onError: (message: string | null) => void;
	advanced?: boolean;
}) {
	const control = editorFor(entry);
	const label = labelFor(entry.key) ?? entry.key;
	const hint = hintFor(entry.key) ?? entry.description;
	const choices = settingChoices(entry);
	const [draft, setDraft] = useState<string | null>(null);
	const [saving, setSaving] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	const input = useRef<HTMLInputElement>(null);
	const trigger = useRef<HTMLButtonElement>(null);
	const editing = draft !== null;
	const threshold = entry.key === "compaction.thresholdPercent";
	const problem = editing && control === "number" ? numberIssue(entry.key, draft) : null;

	useEffect(() => {
		if (editing) input.current?.select();
	}, [editing]);

	function finish() {
		setDraft(null);
		setFailure(null);
		requestAnimationFrame(() => trigger.current?.focus());
	}

	async function commit(value: string | boolean | number) {
		if (saving) return;
		setSaving(true);
		setFailure(null);
		onError(null);
		try {
			await setSetting(entry.key, String(value));
			onChanged({ ...entry, value, source: "user" });
			if (editing) finish();
		} catch (error) {
			// Keep the entered text available for correction or retry.
			setFailure(error instanceof Error ? error.message : String(error));
		} finally {
			setSaving(false);
		}
	}

	return (
		<li className="preference-row" aria-busy={saving}>
			<div className="preference-copy">
				<h3>{label}</h3>
				{advanced && label !== entry.key && <code>{entry.key}</code>}
				{hint && <p>{hint}</p>}
				{failure && <p role="alert">{failure}</p>}
			</div>
			<div className="preference-control">
				{saving && <span role="status">保存中…</span>}
				{control === "boolean" ? (
					<Switch
						label={entry.value === true ? "开" : "关"}
						accessibleLabel={label}
						checked={entry.value === true}
						disabled={saving}
						onCheckedChange={(next) => void commit(next)}
					/>
				) : choices ? (
					<select
						value={String(entry.value ?? "")}
						disabled={saving}
						aria-label={label}
						onChange={(event) => void commit(event.target.value)}
					>
						{!choices.includes(String(entry.value ?? "")) && (
							<option value={String(entry.value ?? "")}>
								{optionLabel(entry.key, String(entry.value ?? ""))}
							</option>
						)}
						{choices.map((choice) => (
							<option key={choice} value={choice}>
								{optionLabel(entry.key, choice)}
							</option>
						))}
					</select>
				) : control === null ? (
					<span>{settingSummary(entry)}</span>
				) : editing ? (
					<form
						onSubmit={(event) => {
							event.preventDefault();
							if (problem || draft === initialText(entry)) return;
							void commit(control === "number" ? Number(draft) : draft);
						}}
					>
						<input
							ref={input}
							value={draft}
							disabled={saving}
							aria-label={label}
							type={control === "number" ? "number" : "text"}
							step={control === "number" ? "any" : undefined}
							placeholder={threshold ? "1–99" : undefined}
							aria-invalid={!!problem && draft.length > 0}
							onKeyDown={(event) => {
								if (event.key === "Escape" && !event.nativeEvent.isComposing) {
									event.stopPropagation();
									finish();
								}
							}}
							onChange={(event) => {
								setDraft(event.target.value);
								setFailure(null);
							}}
						/>
						{threshold && <span>%</span>}
						<button
							type="submit"
							disabled={!!problem || saving || draft === initialText(entry)}
							aria-label="保存"
							title="保存"
						>
							<Check size={16} />
						</button>
						<button type="button" disabled={saving} onClick={finish} aria-label="取消" title="取消">
							<X size={15} />
						</button>
						{threshold && (
							<button
								type="button"
								disabled={saving}
								onClick={() => (initialText(entry) ? void commit(-1) : finish())}
							>
								自动
							</button>
						)}
						{problem && draft.length > 0 && <small role="alert">{problem}</small>}
					</form>
				) : (
					<button
						ref={trigger}
						type="button"
						className="preference-value"
						aria-label={`修改${label}，当前为${settingSummary(entry)}`}
						onClick={() => setDraft(initialText(entry))}
					>
						<span>{settingSummary(entry)}</span>
						<Pencil size={13} aria-hidden="true" />
					</button>
				)}
			</div>
		</li>
	);
}
