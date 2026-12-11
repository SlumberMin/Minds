import { ExecutionHistory } from "./execution-history";
import { ToolDetail } from "./tool-detail";
import { ToolList } from "./tool-list";

export function ToolsView() {
	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1">
			<div className="w-80 shrink-0 overflow-y-auto border-r">
				<ToolList />
			</div>
			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
				<div className="flex-1">
					<ToolDetail />
				</div>
				<div className="max-h-80 shrink-0 border-t overflow-y-auto">
					<ExecutionHistory />
				</div>
			</div>
		</div>
	);
}
