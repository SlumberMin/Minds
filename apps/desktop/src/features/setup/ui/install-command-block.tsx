/**
 * The official one-liner, shown and copyable but never run by Minds.
 *
 * The manual alternative stays collapsed until the user asks for it.
 */
export function InstallCommandBlock({
	command,
	onCopy,
}: {
	command: string;
	onCopy: (command: string) => void;
}) {
	return (
		<details className="mt-5 text-xs text-muted-foreground">
			<summary className="w-fit cursor-pointer rounded-sm hover:text-foreground active:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
				查看手动安装命令
			</summary>
			<pre className="mt-2 select-text overflow-x-auto font-mono text-foreground">{command}</pre>
			<button
				type="button"
				className="mt-2 rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={() => onCopy(command)}
			>
				复制命令
			</button>
		</details>
	);
}
