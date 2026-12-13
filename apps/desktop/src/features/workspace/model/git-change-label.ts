import type { GitFileChange } from "../../../bridge";

/** The two letters a file's state reads as, in one place. */
export function changeLabel(change: GitFileChange): string {
	if (change.untracked) return "未跟踪";
	if (change.staged && change.worktree !== ".") return "已暂存，有改动";
	if (change.staged) return "已暂存";
	switch (change.worktree) {
		case "M":
			return "已修改";
		case "D":
			return "已删除";
		case "A":
			return "已新增";
		case "R":
			return "已重命名";
		case "C":
			return "已复制";
		default:
			return "有改动";
	}
}
