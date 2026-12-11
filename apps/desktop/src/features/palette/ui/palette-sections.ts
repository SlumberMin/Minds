/**
 * Display shaping for the command palette: sections and match highlighting.
 *
 * Ranking stays in `model/fuzzy.ts`; this file only decides how a ranked list
 * is laid out, so the order the keyboard walks is exactly the order on screen.
 */
import type { RankedCommand } from "../model/fuzzy";

export interface PaletteSection {
	key: string;
	label: string;
	items: RankedCommand[];
}

/**
 * Empty query: recents first under their own header, then the registry's
 * groups. Search: groups ordered by their best hit, so the top result stays on
 * top and its neighbours read as a family rather than a shuffled list.
 */
export function sectionsOf(
	ranked: readonly RankedCommand[],
	query: string,
	recent: readonly string[],
): PaletteSection[] {
	const sections: PaletteSection[] = [];
	const byKey = new Map<string, PaletteSection>();
	const browsing = query.trim().length === 0;
	const recentSet = new Set(recent);
	for (const command of ranked) {
		const isRecent = browsing && recentSet.has(command.id);
		const key = isRecent ? "__recent" : command.group;
		let section = byKey.get(key);
		if (!section) {
			section = { key, label: isRecent ? "最近使用" : command.group, items: [] };
			byKey.set(key, section);
			sections.push(section);
		}
		section.items.push(command);
	}
	return sections;
}

export interface TitlePart {
	key: number;
	text: string;
	match: boolean;
}

/**
 * Splits a title into matched / unmatched runs for highlighting. Matches the
 * query as a subsequence of the literal title only; a pinyin or keyword hit has
 * no literal characters to mark, so the title is returned whole.
 */
export function highlightParts(title: string, query: string): TitlePart[] {
	const needle = query.trim().toLowerCase();
	const whole: TitlePart[] = [{ key: 0, text: title, match: false }];
	if (needle.length === 0) return whole;
	const chars = [...title];
	const lower = chars.map((char) => char.toLowerCase());
	const marks = new Set<number>();
	let from = 0;
	for (const char of needle) {
		if (char === " ") continue;
		const found = lower.indexOf(char, from);
		if (found === -1) return whole;
		marks.add(found);
		from = found + 1;
	}
	const parts: TitlePart[] = [];
	let offset = 0;
	for (const [index, char] of chars.entries()) {
		const match = marks.has(index);
		const last = parts.at(-1);
		if (last && last.match === match) last.text += char;
		else parts.push({ key: offset, text: char, match });
		offset += char.length;
	}
	return parts;
}
