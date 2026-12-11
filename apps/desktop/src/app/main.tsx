import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import { currentWindowLabel } from "../bridge/window";
import { ContextMenuPortalProvider } from "../components/context-menu";
import { GlassOverlay } from "../features/glass/ui/glass-overlay";
import { App } from "./App";
import "../styles/index.css";

const root = document.getElementById("root");
if (!root) {
	throw new Error("#root element is missing");
}

/**
 * Which shell this renderer is.
 *
 * The glass overlay is a second window of the same app, not a second app: it
 * loads the same bundle, and the window label says which part to mount. It is
 * always dark — a floating glass panel reads on any wallpaper that way, and
 * its scrim is tuned for it.
 */
const isGlass = currentWindowLabel() === "glass";
if (isGlass) {
	document.documentElement.dataset.window = "glass";
	document.documentElement.classList.add("dark");
}

/** Dev-only Agent Expression Playground: `/?playground=expression`. */
const isPlayground =
	import.meta.env.DEV &&
	new URLSearchParams(window.location.search).get("playground") === "expression";
const ExpressionPlayground = lazy(() =>
	import("../features/expression/ui/playground").then((m) => ({ default: m.ExpressionPlayground })),
);

function Shell() {
	if (isPlayground) {
		return (
			<Suspense fallback={null}>
				<ExpressionPlayground />
			</Suspense>
		);
	}
	return isGlass ? <GlassOverlay /> : <App />;
}

createRoot(root).render(
	<StrictMode>
		<ContextMenuPortalProvider>
			<Shell />
		</ContextMenuPortalProvider>
	</StrictMode>,
);
