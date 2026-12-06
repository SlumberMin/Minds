import { useThemeSync } from "@minds/ui";
import { NavRail } from "../components/nav-rail";
import { HomeScreen } from "../features/home/ui/home-screen";

export function App() {
	useThemeSync();

	return (
		<div className="flex h-screen bg-background text-foreground">
			<NavRail />
			<main className="min-w-0 flex-1 overflow-y-auto">
				<HomeScreen />
			</main>
		</div>
	);
}
