/**
 * The official one-liner, shown and copyable but never run by Minds.
 *
 * Shared by "no engine" and "wrong version": in both cases the answer may be to
 * install by hand, and the command is the same one.
 */
export function InstallCommandBlock({
	command,
	onCopy,
}: {
	command: string;
	onCopy: (command: string) => void;
}) {
	return (
		<div className="mt-5 rounded-lg border border-border p-3">
			<div className="text-2xs text-muted-foreground">或手动运行</div>
			<pre className="mt-1.5 overflow-x-auto font-mono text-2xs">{command}</pre>
			<button
				type="button"
				className="mt-2 rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={() => onCopy(command)}
			>
				复制命令
			</button>
		</div>
	);
}
