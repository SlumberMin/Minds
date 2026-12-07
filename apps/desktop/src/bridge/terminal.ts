import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

const OUTPUT_EVENT = "minds://terminal/output";

export interface TerminalOpenDto {
	id: string;
}

interface TerminalOutputDto {
	sessionId: string;
	data: number[];
	exited: boolean;
	exitCode: number | null;
}

export interface TerminalOutput {
	sessionId: string;
	data: Uint8Array;
	exited: boolean;
	exitCode: number | null;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

function parseOutput(payload: unknown): TerminalOutput {
	if (typeof payload !== "object" || payload === null) {
		throw new Error("terminal output: expected an object");
	}
	const record = payload as Partial<TerminalOutputDto>;
	if (typeof record.sessionId !== "string" || !Array.isArray(record.data)) {
		throw new Error("terminal output: missing sessionId or data");
	}
	// Rust sends a byte array; a Uint8Array is what xterm wants.
	const bytes = new Uint8Array(record.data.length);
	for (let index = 0; index < record.data.length; index += 1) {
		const value = record.data[index];
		if (typeof value !== "number") throw new Error("terminal output: non-numeric byte");
		bytes[index] = value & 0xff;
	}
	return {
		sessionId: record.sessionId,
		data: bytes,
		exited: record.exited === true,
		exitCode: typeof record.exitCode === "number" ? record.exitCode : null,
	};
}

/**
 * Open a shell.
 *
 * The renderer usually names a workspace instead of a directory: it never holds
 * absolute paths, and the shell resolves the workspace root itself.
 */
export async function openTerminal(
	workspaceId: string | null,
	rows: number,
	cols: number,
): Promise<TerminalOpenDto> {
	try {
		return await invoke<TerminalOpenDto>("open_terminal", {
			cwd: null,
			workspaceId,
			rows,
			cols,
		});
	} catch (error) {
		throw toError(error);
	}
}

export async function writeTerminal(sessionId: string, data: string): Promise<void> {
	try {
		await invoke("write_terminal", { sessionId, data });
	} catch (error) {
		throw toError(error);
	}
}

export async function resizeTerminal(sessionId: string, rows: number, cols: number): Promise<void> {
	try {
		await invoke("resize_terminal", { sessionId, rows, cols });
	} catch (error) {
		throw toError(error);
	}
}

export async function closeTerminal(sessionId: string): Promise<void> {
	try {
		await invoke("close_terminal", { sessionId });
	} catch (error) {
		throw toError(error);
	}
}

/** Subscribe to output for every session; callers filter by `sessionId`. */
export async function onTerminalOutput(
	handler: (output: TerminalOutput) => void,
): Promise<UnlistenFn> {
	return listen(OUTPUT_EVENT, (event) => {
		handler(parseOutput(event.payload));
	});
}
