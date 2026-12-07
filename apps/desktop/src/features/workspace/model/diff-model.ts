/**
 * Rendering a unified diff.
 *
 * A diff is text, not two documents: `git diff` already decided which lines
 * changed, and re-deriving that from two buffers would disagree with it in
 * exactly the cases that matter (renames, binary files, deleted files). So the
 * lines are classified here and rendered as they came.
 */

export type DiffLineKind = "header" | "hunk" | "context" | "added" | "removed" | "meta";

export interface DiffLine {
	kind: DiffLineKind;
	text: string;
	/** Old-file line number, when the line exists there. */
	oldLine: number | null;
	/** New-file line number, when the line exists there. */
	newLine: number | null;
}

/** Classify one line of unified diff output. */
export function classify(line: string): DiffLineKind {
	if (line.startsWith("+++ ") || line.startsWith("--- ") || line.startsWith("diff ")) {
		return "meta";
	}
	if (line.startsWith("@@")) return "hunk";
	if (line.startsWith("+")) return "added";
	if (line.startsWith("-")) return "removed";
	// Markdown-ish index lines and mode changes carry no code.
	if (line.startsWith("index ") || line.startsWith("new file") || line.startsWith("deleted file")) {
		return "meta";
	}
	return "context";
}

/**
 * Parse unified diff text into numbered lines.
 *
 * The `@@ -a,b +c,d @@` header resets both counters; every following line
 * advances one or both, which is what makes the gutter numbers match the file.
 */
export function parseDiff(text: string): DiffLine[] {
	const lines: DiffLine[] = [];
	let oldLine = 0;
	let newLine = 0;

	for (const raw of text.split("\n")) {
		if (raw.length === 0) continue;
		const kind = classify(raw);

		if (kind === "hunk") {
			const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(raw);
			oldLine = match ? Number(match[1]) : 0;
			newLine = match ? Number(match[2]) : 0;
			lines.push({ kind, text: raw, oldLine: null, newLine: null });
			continue;
		}
		if (kind === "meta" || kind === "header") {
			lines.push({ kind, text: raw, oldLine: null, newLine: null });
			continue;
		}
		if (kind === "added") {
			lines.push({ kind, text: raw.slice(1), oldLine: null, newLine });
			newLine += 1;
			continue;
		}
		if (kind === "removed") {
			lines.push({ kind, text: raw.slice(1), oldLine, newLine: null });
			oldLine += 1;
			continue;
		}
		// Context: a line starting with a space belongs to both files.
		lines.push({ kind, text: raw.slice(1), oldLine, newLine });
		oldLine += 1;
		newLine += 1;
	}
	return lines;
}

/** Counts for the summary line: `+3 −1`. */
export function diffStats(lines: DiffLine[]): { added: number; removed: number } {
	let added = 0;
	let removed = 0;
	for (const line of lines) {
		if (line.kind === "added") added += 1;
		else if (line.kind === "removed") removed += 1;
	}
	return { added, removed };
}
