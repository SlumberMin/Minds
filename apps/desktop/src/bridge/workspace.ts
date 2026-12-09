import { invoke } from "@tauri-apps/api/core";

/** Mirror of `WorkspaceDto` in src-tauri/src/commands/workspace.rs. */
export interface WorkspaceDto {
	id: string;
	name: string;
}

export type EntryKind = "file" | "directory" | "symlink";

export interface DirEntryDto {
	name: string;
	/** Workspace-relative. The renderer never sees an absolute path. */
	path: string;
	kind: EntryKind;
	size: number | null;
}

export interface DirListingDto {
	workspaceId: string;
	path: string;
	entries: DirEntryDto[];
	truncated: boolean;
}

export interface WorkspaceRpcError {
	code: string;
	message: string;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as Partial<WorkspaceRpcError>;
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

async function call<T>(command: string, args: Record<string, unknown>): Promise<T> {
	try {
		return await invoke<T>(command, args);
	} catch (error) {
		throw toError(error);
	}
}

export async function addWorkspace(path: string): Promise<WorkspaceDto> {
	const raw = await call<unknown>("add_workspace", { path });
	return parseWorkspace(raw, "workspace");
}

export async function listWorkspaces(): Promise<WorkspaceDto[]> {
	const raw = await call<unknown>("list_workspaces", {});
	if (!Array.isArray(raw)) throw new Error("workspaces: expected an array");
	return raw.map((entry, index) => parseWorkspace(entry, `workspaces[${index}]`));
}

export async function listWorkspaceDir(workspaceId: string, path: string): Promise<DirListingDto> {
	const raw = await call<unknown>("list_workspace_dir", { workspaceId, path });
	return parseListing(raw, "listing");
}

/**
 * Replace a file's text.
 *
 * The shell enforces the workspace boundary, so a save can only ever touch a
 * file that is already inside the open folder.
 */
export async function writeWorkspaceFile(
	workspaceId: string,
	path: string,
	text: string,
): Promise<void> {
	await call<void>("write_workspace_file", { workspaceId, path, text });
}

export async function readWorkspaceFile(workspaceId: string, path: string): Promise<string> {
	const raw = await call<unknown>("read_workspace_file", { workspaceId, path });
	if (typeof raw !== "string") throw new Error("file content: expected a string");
	return raw;
}

/** Where a path the runtime named lives inside an open workspace. */
export interface LocatedPathDto {
	workspaceId: string;
	/** Workspace-relative, so the renderer still never holds an absolute path. */
	path: string;
}

/**
 * Resolve an absolute path against the open workspaces.
 *
 * A tool call names paths in the runtime's own terms — absolute, and often
 * outside anything the user opened. The shell resolves them so the renderer
 * never has to: `null` means "not inside any open workspace", which is a
 * normal answer, not an error.
 */
export async function locatePath(path: string): Promise<LocatedPathDto | null> {
	const raw = await call<unknown>("locate_path", { path });
	if (raw === null) return null;
	const record = asObject(raw, "located path");
	return {
		workspaceId: asString(record, "workspaceId", "located path"),
		path: asString(record, "path", "located path"),
	};
}

/**
 * Ask the OS for a directory.
 *
 * Returns the absolute path the user chose, or `null` when they dismissed the
 * dialog. The path goes straight to `addWorkspace`; the renderer keeps only the
 * id it gets back.
 */
export async function pickWorkspaceFolder(): Promise<string | null> {
	const { open } = await import("@tauri-apps/plugin-dialog");
	const selected = await open({ directory: true, multiple: false });
	return typeof selected === "string" ? selected : null;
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

function asNumber(record: Record<string, unknown>, key: string, path: string): number {
	const field = record[key];
	if (typeof field !== "number" || !Number.isFinite(field)) {
		throw new Error(`${path}.${key}: expected a number`);
	}
	return field;
}

function parseWorkspace(value: unknown, path: string): WorkspaceDto {
	const record = asObject(value, path);
	return { id: asString(record, "id", path), name: asString(record, "name", path) };
}

function parseEntry(value: unknown, path: string): DirEntryDto {
	const record = asObject(value, path);
	const kind = asString(record, "kind", path);
	if (kind !== "file" && kind !== "directory" && kind !== "symlink") {
		throw new Error(`${path}.kind: unknown kind ${kind}`);
	}
	const size = record.size;
	return {
		name: asString(record, "name", path),
		path: asString(record, "path", path),
		kind,
		size: typeof size === "number" ? size : null,
	};
}

function parseListing(value: unknown, path: string): DirListingDto {
	const record = asObject(value, path);
	const entries = record.entries;
	if (!Array.isArray(entries)) throw new Error(`${path}.entries: expected an array`);
	return {
		workspaceId: asString(record, "workspaceId", path),
		path: asString(record, "path", path),
		entries: entries.map((entry, index) => parseEntry(entry, `${path}.entries[${index}]`)),
		truncated: record.truncated === true,
	};
}

/** Mirror of `Checkpoint` in crates/workspace/src/checkpoints.rs. */
export interface CheckpointDto {
	id: number;
	/** Canonical workspace root that owns the snapshot. */
	workspace: string;
	path: string;
	takenAt: number;
	bytes: number;
}

/** Snapshots recorded for one workspace file, newest first. */
export async function listCheckpoints(workspaceId: string, path: string): Promise<CheckpointDto[]> {
	const raw = await call<unknown>("list_checkpoints", { workspaceId, path });
	if (!Array.isArray(raw)) throw new Error("checkpoints: expected an array");
	return raw.map((entry, index) => {
		const record = asObject(entry, `checkpoints[${index}]`);
		return {
			id: asNumber(record, "id", `checkpoints[${index}]`),
			workspace: asString(record, "workspace", `checkpoints[${index}]`),
			path: asString(record, "path", `checkpoints[${index}]`),
			takenAt: asNumber(record, "takenAt", `checkpoints[${index}]`),
			bytes: asNumber(record, "bytes", `checkpoints[${index}]`),
		};
	});
}

/**
 * Restore a snapshot.
 *
 * The restore itself records a checkpoint, so a mistaken undo is one click from
 * being undone.
 */
export async function restoreCheckpoint(
	workspaceId: string,
	path: string,
	checkpointId: number,
): Promise<void> {
	await call<void>("restore_checkpoint", { workspaceId, path, checkpointId });
}
