import { useEffect, useState } from "react";

/**
 * Local branch picker for the Git panel (plan 3.5).
 *
 * Only existing local branches are offered; the host refuses a switch while
 * the worktree has changes, and that refusal is shown by the panel as-is.
 */
export function BranchSwitcher({
	current,
	listBranches,
	onSwitch,
}: {
	current: string | null;
	listBranches: () => Promise<string[]>;
	onSwitch: (branch: string) => void;
}) {
	const [branches, setBranches] = useState<string[]>([]);

	useEffect(() => {
		let cancelled = false;
		void listBranches()
			.then((names) => {
				if (!cancelled) setBranches(names);
			})
			.catch(() => {
				if (!cancelled) setBranches([]);
			});
		return () => {
			cancelled = true;
		};
	}, [listBranches]);

	if (branches.length < 2) return null;
	return (
		<select
			aria-label="切换分支"
			value={current ?? ""}
			className="minds-field ml-auto max-w-32 rounded-md border border-border bg-transparent px-1 py-0.5 text-2xs"
			onChange={(event) => {
				if (event.target.value !== current) onSwitch(event.target.value);
			}}
		>
			{current === null && <option value="">游离 HEAD</option>}
			{branches.map((name) => (
				<option key={name} value={name}>
					{name}
				</option>
			))}
		</select>
	);
}
