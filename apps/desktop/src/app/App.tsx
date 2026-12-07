import { useThemeSync } from "@minds/ui";
import { useEffect } from "react";
import { RuntimeStatusDot } from "../components/runtime-status-dot";
import { ThemeSwitcher } from "../components/theme-switcher";
import { useConversationStore } from "../features/conversation/model/conversation-store";
import { getDemoRuntimeId } from "../features/conversation/model/runtime-port";
import { ConversationView } from "../features/conversation/ui/conversation-view";

/** Demo session until the session index lands (Phase 2). */
const DEMO_SESSION = { sessionId: "demo-session", cwd: null, title: "演示会话" } as const;

export function App() {
	useThemeSync();

	const open = useConversationStore((state) => state.open);
	const sessionTitle = useConversationStore((state) => state.sessionTitle);

	useEffect(() => {
		void open(DEMO_SESSION, getDemoRuntimeId());
	}, [open]);

	return (
		<div className="flex h-full flex-col bg-background text-foreground">
			<header className="flex h-11 shrink-0 items-center gap-3 border-b border-border px-4">
				<span className="text-sm font-medium tracking-tight">Minds</span>
				{sessionTitle && (
					<>
						<span aria-hidden="true" className="text-muted-foreground">
							/
						</span>
						<span className="truncate text-sm text-muted-foreground">{sessionTitle}</span>
					</>
				)}
				<div className="ml-auto flex items-center gap-3">
					<span className="text-2xs text-muted-foreground">合成 Runtime · Phase 1</span>
					<RuntimeStatusDot />
					<ThemeSwitcher />
				</div>
			</header>

			<main className="mx-auto flex min-h-0 w-full max-w-[760px] flex-1 flex-col px-6 py-5">
				<ConversationView />
			</main>
		</div>
	);
}
