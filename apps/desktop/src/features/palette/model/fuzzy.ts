/**
 * Fuzzy matching and ranking for the command palette.
 *
 * Pure functions: the palette's feel is entirely decided here, so it is tested
 * exhaustively rather than tuned by hand in the view.
 *
 * Scoring (higher is better):
 *   +10 per consecutive run of matched characters (typing "new" in "new chat")
 *   +6 when the match starts a word (after a space, dash or a camel hump)
 *   +8 when the match starts the title
 *   -1 per skipped character, capped so a long tail cannot dominate
 *   length penalty: a shorter title wins on equal scores
 *
 * Chinese titles get a pinyin key so `xjhh` finds 新建会话: full initials plus
 * full syllables are both searchable. The mapping below covers the characters
 * Minds actually uses in its own commands; anything unmapped falls back to the
 * literal character, which never produces a false match.
 */

import type { CommandGroup } from "./command-registry";

/** Initials and full readings for the characters our command titles use. */
const PINYIN: Record<string, { initials: string; full: string }> = {
	新: { initials: "x", full: "xin" },
	建: { initials: "j", full: "jian" },
	会: { initials: "h", full: "hui" },
	话: { initials: "h", full: "hua" },
	切: { initials: "q", full: "qie" },
	换: { initials: "h", full: "huan" },
	模: { initials: "m", full: "mo" },
	型: { initials: "x", full: "xing" },
	审: { initials: "s", full: "shen" },
	批: { initials: "p", full: "pi" },
	设: { initials: "s", full: "she" },
	置: { initials: "z", full: "zhi" },
	命: { initials: "m", full: "ming" },
	令: { initials: "l", full: "ling" },
	关: { initials: "g", full: "guan" },
	于: { initials: "y", full: "yu" },
	主: { initials: "z", full: "zhu" },
	题: { initials: "t", full: "ti" },
	中: { initials: "z", full: "zhong" },
	止: { initials: "z", full: "zhi" },
	工: { initials: "g", full: "gong" },
	作: { initials: "z", full: "zuo" },
	区: { initials: "q", full: "qu" },
	列: { initials: "l", full: "lie" },
	表: { initials: "b", full: "biao" },
	打: { initials: "d", full: "da" },
	开: { initials: "k", full: "kai" },
	清: { initials: "q", full: "qing" },
	除: { initials: "c", full: "chu" },
	上: { initials: "s", full: "shang" },
	下: { initials: "x", full: "xia" },
	一: { initials: "y", full: "yi" },
	条: { initials: "t", full: "tiao" },
	文: { initials: "w", full: "wen" },
	档: { initials: "d", full: "dang" },
	回: { initials: "h", full: "hui" },
	到: { initials: "d", full: "dao" },
	最: { initials: "z", full: "zui" },
};

/** Initials and full syllables for a title, plus the original text. */
export function pinyinKeys(text: string): string[] {
	const initials = [...text].map((char) => PINYIN[char]?.initials ?? char).join("");
	const full = [...text].map((char) => PINYIN[char]?.full ?? char).join("");
	return [initials, full];
}

interface Candidate {
	text: string;
	/** Precomputed lowercase haystack variants, including pinyin. */
	haystacks: string[];
}

function candidateFor(title: string, keywords: readonly string[]): Candidate {
	const variants = [title, ...keywords].map((value) => value.toLowerCase());
	const pinyin = pinyinKeys(title);
	return {
		text: title,
		haystacks: [...variants, ...pinyin.map((value) => value.toLowerCase())],
	};
}

/**
 * Score one haystack against a lowercased query. Returns `null` when the query
 * is not a subsequence of the haystack.
 */
export function scoreMatch(haystack: string, query: string): number | null {
	if (query.length === 0) return 0;
	let haystackIndex = 0;
	let score = 0;
	let previousMatch = -2;
	let skipped = 0;

	for (const char of query) {
		const found = haystack.indexOf(char, haystackIndex);
		if (found === -1) return null;

		skipped += found - haystackIndex;
		if (found === previousMatch + 1) {
			// Consecutive characters: the strongest signal that this is the
			// intended command.
			score += 10;
		} else {
			score += 1;
			const previousChar = found > 0 ? haystack[found - 1] : " ";
			if (found === 0) score += 8;
			else if (previousChar === " " || previousChar === "-" || previousChar === ":") score += 6;
		}

		previousMatch = found;
		haystackIndex = found + 1;
	}

	// Long gaps hurt, but only up to a point: a match spread over a very long
	// keyword should not fall below a near-perfect short one.
	score -= Math.min(skipped, 40);
	// Prefer the shorter title when scores are close.
	score -= Math.min(haystack.length, 100) / 100;
	return score;
}

export interface RankedCommand {
	id: string;
	title: string;
	group: CommandGroup;
	/** Set when the command has a keyboard shortcut to display. */
	shortcut: string | null;
	/** Why it cannot run right now, or `null` when it can. */
	disabled: string | null;
	score: number;
}

export interface RankableCommand {
	id: string;
	title: string;
	group: CommandGroup;
	keywords?: readonly string[];
	shortcut?: string;
	searchOnly?: boolean;
	disabledReason?: () => string | null;
}

/**
 * Rank commands for `query`.
 *
 * An empty query returns a browsable list: recent commands first, then the
 * rest in registry order, and nothing that is `searchOnly` unless it is one of
 * those recents. Otherwise only matches, best first, ties broken by the shorter
 * title and then by id so the order is deterministic.
 */
export function rankCommands(
	commands: readonly RankableCommand[],
	query: string,
	recent: readonly string[] = [],
): RankedCommand[] {
	const needle = query.trim().toLowerCase();
	const scored: RankedCommand[] = [];

	for (const command of commands) {
		const isRecent = recent.includes(command.id);
		if (needle.length === 0 && command.searchOnly && !isRecent) continue;
		const candidate = candidateFor(command.title, command.keywords ?? []);
		let best: number | null = null;
		for (const haystack of candidate.haystacks) {
			const score = scoreMatch(haystack, needle);
			if (score === null) continue;
			if (best === null || score > best) best = score;
		}
		if (best === null) continue;
		scored.push({
			id: command.id,
			title: command.title,
			group: command.group,
			shortcut: command.shortcut ?? null,
			disabled: command.disabledReason?.() ?? null,
			score: best,
		});
	}

	if (needle.length === 0) {
		const order = new Map(recent.map((id, index) => [id, index]));
		// A stable sort keeps registry order for everything that is not recent.
		return scored.sort(
			(left, right) =>
				(order.get(left.id) ?? recent.length) - (order.get(right.id) ?? recent.length),
		);
	}

	scored.sort((left, right) => {
		if (right.score !== left.score) return right.score - left.score;
		if (left.title.length !== right.title.length) return left.title.length - right.title.length;
		return left.id.localeCompare(right.id);
	});
	return scored;
}
