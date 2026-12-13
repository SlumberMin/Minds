import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import { currentWindowLabel } from "../bridge/window";
import { ContextMenuPortalProvider } from "../components/context-menu";
import { ViewBoundary } from "../components/view-boundary";
import "../styles/index.css";

const root = document.getElementById("root");
if (!root) {
	throw new Error("#root element is missing");
}

// Both webviews share this HTML entry. The floating panel's scrim needs the
// dark theme before its own stylesheet arrives, even on a light wallpaper.
const isGlass = currentWindowLabel() === "glass";
if (isGlass) {
	document.documentElement.dataset.window = "glass";
	document.documentElement.classList.add("dark");
}

// Each webview only needs one shell. In particular the glass window never
// needs to evaluate the workbench's stores or mount its runtime.
const Shell = lazy(async () => {
	if (
		import.meta.env.DEV &&
		new URLSearchParams(location.search).get("playground") === "expression"
	) {
		const { ExpressionPlayground } = await import("../features/expression/ui/playground");
		return { default: ExpressionPlayground };
	}
	if (isGlass) {
		const { GlassOverlay } = await import("../features/glass/ui/glass-overlay");
		return { default: GlassOverlay };
	}
	const { App } = await import("./App");
	return { default: App };
});

createRoot(root).render(
	<StrictMode>
		<ContextMenuPortalProvider>
			<ViewBoundary title="窗口加载失败。">
				<Suspense
					fallback={
						isGlass ? null : (
							<p role="status" className="sr-only">
								正在打开工作台…
							</p>
						)
					}
				>
					<Shell />
				</Suspense>
			</ViewBoundary>
		</ContextMenuPortalProvider>
	</StrictMode>,
);
