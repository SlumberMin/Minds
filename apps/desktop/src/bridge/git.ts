import { invoke } from "@tauri-apps/api/core";

/** Codes the shell uses for the two normal answers. */
function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

/** Mirror of `FileChange` in crates/git/src/lib.rs. */
export interface GitFileChange {
	path: string;
	index: string;
	worktree: string;
	staged: boolean;
	untracked: boolean;
	/** In the index but outside the opened workspace; a commit still includes it. */
	outsideWorkspace: boolean;
	originalPath: string | null;
}

/** Mirror of `RepositoryState`. */
export interface RepositoryState {
	branch: string | null;
	detached: boolean;
	unborn: boolean;
	head: string | null;
	upstream: string | null;
	ahead: number;
	behind: number;
	stashCount: number;
	changes: GitFileChange[];
}

/** Mirror of `Worktree`. */
export interface GitWorktree {
	name: string;
	branch: string | null;
	head: string | null;
	bare: boolean;
	detached: boolean;
	locked: boolean;
	main: boolean;
}

function asObject(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	return value as Record<string, unknown>;
}

function asString(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

function asCount(record: Record<string, unknown>, key: string, path: string): number {
	const field = record[key];
	if (typeof field !== "number" || !Number.isFinite(field)) {
		throw new Error(`${path}.${key}: expected a number`);
	}
	return field;
}

function optionalString(record: Record<string, unknown>, key: string): string | null {
	const field = record[key];
	return typeof field === "string" ? field : null;
}

function parseChange(value: unknown, path: string): GitFileChange {
	const record = asObject(value, path);
	return {
		path: asString(record, "path", path),
		index: asString(record, "index", path),
		worktree: asString(record, "worktree", path),
		staged: record.staged === true,
		untracked: record.untracked === true,
		outsideWorkspace: record.outsideWorkspace === true,
		originalPath: optionalString(record, "originalPath"),
	};
}

function parseRepository(value: unknown, path: string): RepositoryState {
	const record = asObject(value, path);
	const changes = record.changes;
	if (!Array.isArray(changes)) throw new Error(`${path}.changes: expected an array`);
	return {
		branch: optionalString(record, "branch"),
		detached: record.detached === true,
		unborn: record.unborn === true,
		head: optionalString(record, "head"),
		upstream: optionalString(record, "upstream"),
		ahead: asCount(record, "ahead", path),
		behind: asCount(record, "behind", path),
		stashCount: asCount(record, "stashCount", path),
		changes: changes.map((change, index) => parseChange(change, `${path}.changes[${index}]`)),
	};
}

/**
 * Repository state for a workspace.
 *
 * `null` means the folder is not a repository — a normal answer, not an error.
 */
export async function gitStatus(workspaceId: string): Promise<RepositoryState | null> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("git_status", { workspaceId });
	} catch (error) {
		throw toError(error);
	}
	if (raw === null) return null;
	return parseRepository(raw, "repository");
}

export async function gitWorktrees(workspaceId: string): Promise<GitWorktree[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("git_worktrees", { workspaceId });
	} catch (error) {
		throw toError(error);
	}
	if (!Array.isArray(raw)) throw new Error("worktrees: expected an array");
	return raw.map((entry, index) => {
		const record = asObject(entry, `worktrees[${index}]`);
		return {
			name: asString(record, "name", `worktrees[${index}]`),
			branch: optionalString(record, "branch"),
			head: optionalString(record, "head"),
			bare: record.bare === true,
			detached: record.detached === true,
			locked: record.locked === true,
			main: record.main === true,
		};
	});
}

/**
 * A file's unified diff against HEAD.
 *
 * Unified text rather than two buffers: a deleted file has no contents to diff
 * against, and the text renders at any width without a second editor instance.
 */
export async function gitDiff(workspaceId: string, path: string): Promise<string> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("git_diff", { workspaceId, path });
	} catch (error) {
		throw toError(error);
	}
	if (typeof raw !== "string") throw new Error("git diff: expected text");
	return raw;
}

/**
 * Stage the given workspace-relative paths for the next commit.
 *
 * Staging is trivially reversible (`git reset`), which is why the panel offers
 * it per row without a heavier confirmation flow.
 */
export async function gitStage(workspaceId: string, paths: string[]): Promise<void> {
	try {
		await invoke("git_stage", { workspaceId, paths });
	} catch (error) {
		throw toError(error);
	}
}

/** Unstage the given paths; the worktree keeps its edits. */
export async function gitUnstage(workspaceId: string, paths: string[]): Promise<void> {
	try {
		await invoke("git_unstage", { workspaceId, paths });
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Commit the staged changes; resolves to `"<short-hash> <subject>"`.
 *
 * The message is whatever the user typed — never generated on their behalf.
 */
export async function gitCommit(workspaceId: string, message: string): Promise<string> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("git_commit", { workspaceId, message });
	} catch (error) {
		throw toError(error);
	}
	if (typeof raw !== "string") throw new Error("git commit: expected a summary line");
	return raw;
}

/**
 * Throw away unstaged edits to tracked files. The host snapshots each file
 * first, so the discard can be undone from the file's history.
 */
export async function gitDiscard(workspaceId: string, paths: string[]): Promise<void> {
	try {
		await invoke("git_discard", { workspaceId, paths });
	} catch (error) {
		throw toError(error);
	}
}

export async function gitBranches(workspaceId: string): Promise<string[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("git_branches", { workspaceId });
	} catch (error) {
		throw toError(error);
	}
	if (!Array.isArray(raw) || !raw.every((name) => typeof name === "string")) {
		throw new Error("git branches: expected a list of names");
	}
	return raw;
}

/** Switch to an existing local branch; the host refuses with uncommitted changes. */
export async function gitSwitchBranch(workspaceId: string, branch: string): Promise<void> {
	try {
		await invoke("git_switch_branch", { workspaceId, branch });
	} catch (error) {
		throw toError(error);
	}
}
