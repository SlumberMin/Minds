/**
 * File tree state.
 *
 * The tree is stored flat — a map of path to listing — plus a set of expanded
 * directories. That keeps expansion independent of load order and makes the
 * whole thing testable without rendering: `visibleRows` is a pure function of
 * the map plus the expanded set.
 */
import { create } from "zustand";
import type { DirEntryDto } from "../../../bridge";

export interface TreeState {
	/** Listings by directory path; `""` is the root. */
	listings: Record<string, DirEntryDto[]>;
	expanded: Set<string>;
	loading: Set<string>;
	error: string | null;
}

export const initialTreeState: TreeState = {
	listings: {},
	expanded: new Set(),
	loading: new Set(),
	error: null,
};

export interface TreeRow {
	entry: DirEntryDto;
	/** Nesting level, so the view does not have to recompute it. */
	depth: number;
}

/**
 * Flatten the loaded tree into rows, depth-first, honouring expansion.
 *
 * A directory that has not been loaded yet contributes a row and nothing else,
 * which is what lets the view load lazily.
 */
export function visibleRows(state: TreeState): TreeRow[] {
	const rows: TreeRow[] = [];

	const walk = (directory: string, depth: number): void => {
		const entries = state.listings[directory];
		if (!entries) return;
		for (const entry of entries) {
			rows.push({ entry, depth });
			if (entry.kind === "directory" && state.expanded.has(entry.path)) {
				walk(entry.path, depth + 1);
			}
		}
	};

	walk("", 0);
	return rows;
}

/** A short, human description of an entry for a tooltip. */
export function entrySizeLabel(entry: DirEntryDto): string | null {
	if (entry.kind !== "file" || entry.size === null) return null;
	if (entry.size < 1024) return `${entry.size} B`;
	if (entry.size < 1024 * 1024) return `${(entry.size / 1024).toFixed(1)} kB`;
	return `${(entry.size / (1024 * 1024)).toFixed(1)} MB`;
}

/** Extension → an icon hint; deliberately coarse rather than a big icon map. */
export function fileKindHint(name: string): "code" | "text" | "config" | "other" {
	const dot = name.lastIndexOf(".");
	if (dot <= 0) return "other";
	const extension = name.slice(dot + 1).toLowerCase();
	if (["ts", "tsx", "js", "jsx", "rs", "py", "go", "c", "h", "cpp"].includes(extension)) {
		return "code";
	}
	if (["md", "txt", "rst"].includes(extension)) return "text";
	if (["json", "jsonc", "yml", "yaml", "toml", "lock"].includes(extension)) return "config";
	return "other";
}

interface TreeStore extends TreeState {
	load: (workspaceId: string, path: string) => Promise<void>;
	toggle: (workspaceId: string, path: string) => Promise<void>;
	reset: () => void;
}

export const useTreeStore = create<TreeStore>()((set, get) => {
	// Bumped by reset(): a load that started before a workspace switch must
	// not write its listing into the new workspace's tree afterwards.
	let generation = 0;

	return {
		...initialTreeState,

		load: async (workspaceId, path) => {
			const myGeneration = generation;
			set((state) => ({
				loading: new Set(state.loading).add(path),
				error: null,
			}));
			try {
				const { isTauriHost, listWorkspaceDir } = await import("../../../bridge");
				if (!isTauriHost) {
					// The browser preview has no filesystem; an empty root is honest.
					set((state) => {
						const loading = new Set(state.loading);
						loading.delete(path);
						return { loading, listings: { ...state.listings, [path]: [] } };
					});
					return;
				}
				const listing = await listWorkspaceDir(workspaceId, path);
				if (generation !== myGeneration) return;
				set((state) => {
					const loading = new Set(state.loading);
					loading.delete(path);
					return {
						loading,
						listings: { ...state.listings, [path]: listing.entries },
					};
				});
			} catch (error) {
				set((state) => {
					const loading = new Set(state.loading);
					loading.delete(path);
					return {
						loading,
						error: error instanceof Error ? error.message : String(error),
					};
				});
			}
		},

		toggle: async (workspaceId, path) => {
			const expanded = new Set(get().expanded);
			if (expanded.has(path)) {
				expanded.delete(path);
				set({ expanded });
				return;
			}
			expanded.add(path);
			set({ expanded });
			// Load on first expansion; a cached listing is reused.
			if (!get().listings[path]) {
				await get().load(workspaceId, path);
			}
		},

		reset: () => {
			generation += 1;
			set({ ...initialTreeState, expanded: new Set(), loading: new Set() });
		},
	};
});
