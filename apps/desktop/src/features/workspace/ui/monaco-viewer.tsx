import { useThemeStore } from "@minds/ui";
import Editor, { type OnMount } from "@monaco-editor/react";
import { useEffect, useRef, useState } from "react";
import {
	listCheckpoints,
	readWorkspaceFile,
	restoreCheckpoint,
	writeWorkspaceFile,
} from "../../../bridge";
import {
	canSave,
	failed,
	initialSaveState,
	isDirty,
	type SaveState,
	saved,
	saveLabel,
} from "../model/save-model";
import { configureMonaco } from "./monaco-loader";
import { defineMindsThemes, editorOptions, languageFor } from "./monaco-setup";

// Must run before the first `<Editor>` renders: @monaco-editor/react asks the
// loader for Monaco as it mounts, and an unconfigured loader downloads from a
// CDN — which fails offline and takes the whole view down with it.
configureMonaco();

interface MonacoViewerProps {
	workspaceId: string;
	path: string | null;
}

interface CheckpointDto {
	id: number;
	path: string;
	takenAt: number;
	bytes: number;
}

type State =
	| { phase: "empty" }
	| { phase: "loading" }
	| { phase: "ready"; text: string }
	| { phase: "error"; message: string };

/**
 * Read-only Monaco view of a workspace file.
 *
 * Read-only for now: writing needs a save path that respects the workspace
 * boundary and a dirty-state story, which is its own task. Showing syntax and
 * correct colours is the part that belongs with 3.3.
 */
export function MonacoViewer({ workspaceId, path }: MonacoViewerProps) {
	const [state, setState] = useState<State>({ phase: "empty" });
	const [save, setSave] = useState<SaveState>(initialSaveState);
	const [history, setHistory] = useState<CheckpointDto[]>([]);
	const [showHistory, setShowHistory] = useState(false);
	const mode = useThemeStore((store) => store.mode);

	/** Push the editor contents into the model. */
	const setDraft = (draft: string): void => {
		setSave((current) => ({ ...current, draft, phase: "idle", error: null }));
	};

	const saveNow = async (): Promise<void> => {
		if (!path) return;
		const draft = save.draft;
		setSave((current) => ({ ...current, phase: "saving", error: null }));
		try {
			await writeWorkspaceFile(workspaceId, path, draft);
			// The baseline moves only once the disk accepted the write, so the dot
			// cannot clear on a save that failed.
			setSave((current) => saved({ ...current, draft }));
			setState({ phase: "ready", text: draft });
		} catch (error) {
			setSave((current) => failed(current, error instanceof Error ? error.message : String(error)));
		}
	};

	const dirty = isDirty(save);

	/** Snapshots are read on demand: most visits to a file never open them. */
	const openHistory = async (): Promise<void> => {
		if (!path) return;
		setShowHistory((current) => !current);
		try {
			setHistory(await listCheckpoints(workspaceId, path));
		} catch {
			// A missing history is not an error worth a banner.
			setHistory([]);
		}
	};

	/** Restore one snapshot, then re-read the file. */
	const restore = async (checkpointId: number): Promise<void> => {
		if (!path) return;
		try {
			await restoreCheckpoint(workspaceId, path, checkpointId);
			const text = await readWorkspaceFile(workspaceId, path);
			setState({ phase: "ready", text });
			setSave({ draft: text, saved: text, phase: "idle", error: null });
			setHistory(await listCheckpoints(workspaceId, path));
		} catch (error) {
			setSave((current) => failed(current, error instanceof Error ? error.message : String(error)));
		}
	};

	useEffect(() => {
		if (!path) {
			setState({ phase: "empty" });
			return;
		}
		let cancelled = false;
		setState({ phase: "loading" });
		setSave(initialSaveState);
		void (async () => {
			try {
				const text = await readWorkspaceFile(workspaceId, path);
				if (!cancelled) {
					setState({ phase: "ready", text });
					setSave({ draft: text, saved: text, phase: "idle", error: null });
				}
			} catch (error) {
				if (!cancelled) {
					setState({
						phase: "error",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [workspaceId, path]);

	// Ctrl/Cmd+S saves, which is what every editor muscle memory expects.
	// The handler reads the latest saveNow through a ref so the listener is
	// bound once per dirty-state change instead of on every render.
	const saveNowRef = useRef(saveNow);
	saveNowRef.current = saveNow;
	useEffect(() => {
		if (!dirty) return;
		const onKey = (event: KeyboardEvent): void => {
			if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
				event.preventDefault();
				void saveNowRef.current();
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [dirty]);

	// `system` follows the OS; the `.dark` class is what the theme store sets.
	const dark =
		mode === "dark" ||
		(mode === "system" &&
			typeof window !== "undefined" &&
			window.matchMedia("(prefers-color-scheme: dark)").matches);

	const onMount: OnMount = (editor, monaco) => {
		// The loader is already configured at module scope; this only defines the
		// themes, which need the live namespace Monaco hands back.
		defineMindsThemes(monaco);
		monaco.editor.setTheme(dark ? "minds-dark" : "minds-light");
		editor.updateOptions(editorOptions());
	};

	if (state.phase === "empty") {
		return (
			<div className="flex flex-1 items-center justify-center">
				<p className="text-2xs text-muted-foreground">从左侧选择文件查看。</p>
			</div>
		);
	}

	if (state.phase === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center" aria-busy="true">
				<p className="text-2xs text-muted-foreground">正在读取…</p>
			</div>
		);
	}

	if (state.phase === "error") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1.5 px-6 text-center">
				<p role="alert" className="text-sm">
					无法打开这个文件。
				</p>
				<p className="max-w-md text-2xs leading-relaxed text-muted-foreground">{state.message}</p>
			</div>
		);
	}

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
				<span className="truncate font-mono text-2xs">{path}</span>
				{dirty && (
					<span className="shrink-0 text-2xs text-muted-foreground" title="有未保存的修改">
						●
					</span>
				)}
				<span className="ml-auto shrink-0 text-2xs text-muted-foreground tabular-nums">
					{saveLabel(save)}
				</span>
				<button
					type="button"
					aria-pressed={showHistory}
					title="查看保存前的版本"
					className={`minds-pressable shrink-0 rounded-md px-2 py-0.5 text-2xs transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none ${showHistory ? "bg-accent text-foreground" : "text-muted-foreground hover:bg-accent hover:text-foreground"}`}
					onClick={() => void openHistory()}
				>
					历史
				</button>
				<button
					type="button"
					disabled={!canSave(save)}
					title="保存 (Ctrl+S)"
					className="shrink-0 rounded-md bg-primary px-2 py-0.5 text-2xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
					onClick={() => void saveNow()}
				>
					保存
				</button>
			</div>
			{save.error && (
				<p role="alert" className="border-b border-destructive/40 px-3 py-1 text-2xs">
					{save.error}
				</p>
			)}
			{showHistory && (
				<div className="max-h-40 shrink-0 overflow-y-auto border-b border-border px-3 py-1.5">
					{history.length === 0 ? (
						<p className="text-2xs text-muted-foreground">
							还没有保存记录。每次保存前都会自动留一份。
						</p>
					) : (
						<ul className="space-y-0.5">
							{history.map((entry) => (
								<li key={entry.id} className="flex items-baseline gap-2 text-2xs">
									<span className="w-32 shrink-0 text-muted-foreground">
										{new Date(entry.takenAt * 1000).toLocaleString()}
									</span>
									<span className="w-16 shrink-0 text-muted-foreground">
										{formatBytes(entry.bytes)}
									</span>
									<button
										type="button"
										className="minds-pressable rounded-md px-1.5 py-0.5 hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
										onClick={() => void restore(entry.id)}
									>
										恢复
									</button>
								</li>
							))}
						</ul>
					)}
				</div>
			)}
			<div className="min-h-0 flex-1">
				<Editor
					key={`${workspaceId}:${path}`}
					value={save.draft || state.text}
					language={path ? languageFor(path) : "plaintext"}
					theme={dark ? "minds-dark" : "minds-light"}
					loading={<span className="text-2xs text-muted-foreground">正在加载编辑器…</span>}
					onMount={onMount}
					onChange={(value) => setDraft(value ?? "")}
				/>
			</div>
		</div>
	);
}

/** A byte count a person can read at a glance. */
function formatBytes(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
	return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
