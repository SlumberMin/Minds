import { useEffect } from "react";

import { useToolsStore } from "../model/tools-store";

import { ExecutionHistory } from "./execution-history";
import { ToolDetail } from "./tool-detail";
import { ToolList } from "./tool-list";

export function ToolsView() {
	const load = useToolsStore((s) => s.load);
	const isLoading = useToolsStore((s) => s.isLoading);
	const error = useToolsStore((s) => s.error);

	useEffect(() => {
		void load();
	}, [load]);

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1">
			<div className="w-80 shrink-0 overflow-y-auto border-r">
				<ToolList />
			</div>
			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
				<div className="flex-1">
					{error ? (
						<p className="p-6 text-sm text-destructive">{error}</p>
					) : isLoading ? (
						<div className="flex flex-1 items-center justify-center p-6">
							<span className="text-2xs text-muted-foreground">正在加载工具…</span>
						</div>
					) : (
						<ToolDetail />
					)}
				</div>
				<div className="max-h-80 shrink-0 border-t overflow-y-auto">
					<ExecutionHistory />
				</div>
			</div>
		</div>
	);
}
