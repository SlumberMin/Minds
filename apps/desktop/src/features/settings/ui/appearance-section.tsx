import { useState } from "react";
import { ThemeSwitcher } from "../../../components/theme-switcher";
import {
	type AppearancePrefs,
	type GlassStrength,
	readAppearance,
	writeAppearance,
} from "../model/appearance";
import { ExpressionSection } from "./expression-section";

const STRENGTHS: { value: GlassStrength; label: string }[] = [
	{ value: "subtle", label: "轻微" },
	{ value: "balanced", label: "标准" },
	{ value: "vivid", label: "强烈" },
];

/**
 * Theme and material: light/dark/system, then how much glass to draw.
 *
 * The theme mode is Minds' own store rather than a runtime key, so it changes
 * the moment it is picked; the material preference is written to this app's
 * storage and applied to the document, never to the runtime's config.
 */
export function AppearanceSection() {
	const [prefs, setPrefs] = useState<AppearancePrefs>(() => readAppearance());

	const update = (next: AppearancePrefs) => {
		setPrefs(next);
		writeAppearance(next);
		// CSS reads attributes on <html>; apply immediately so the preview is
		// visible without a restart.
		document.documentElement.dataset.glass = next.glass;
		document.documentElement.dataset.glassStrength = next.strength;
	};

	// Leaf-tab segments (motion.md §8): selection is carried by aria-pressed.
	const buttonClass = (_selected: boolean) =>
		"minds-segment px-2.5 py-0.5 text-2xs hover:text-foreground disabled:opacity-40";

	return (
		<>
			<section className="border-b border-border px-4 py-4" aria-label="外观">
				<h2 className="mb-2 text-sm font-semibold">外观</h2>
				<div className="space-y-2">
					<div className="flex items-center gap-2">
						<span className="w-16 shrink-0 text-2xs text-muted-foreground">主题</span>
						<ThemeSwitcher />
					</div>
					<fieldset className="flex items-center gap-2">
						<legend className="sr-only">材质</legend>
						<span aria-hidden="true" className="w-16 shrink-0 text-2xs text-muted-foreground">
							材质
						</span>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{(
								[
									{ value: "liquid", label: "液态玻璃" },
									{ value: "classic", label: "经典纯色" },
								] as const
							).map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={prefs.glass === option.value}
									className={buttonClass(prefs.glass === option.value)}
									onClick={() => update({ ...prefs, glass: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>
					<fieldset className="flex items-center gap-2">
						<legend className="sr-only">玻璃程度</legend>
						<span aria-hidden="true" className="w-16 shrink-0 text-2xs text-muted-foreground">
							玻璃程度
						</span>
						<div className="minds-segmented flex gap-0.5 p-0.5">
							{STRENGTHS.map((option) => (
								<button
									key={option.value}
									type="button"
									aria-pressed={prefs.strength === option.value}
									disabled={prefs.glass === "classic"}
									className={buttonClass(prefs.strength === option.value)}
									onClick={() => update({ ...prefs, strength: option.value })}
								>
									{option.label}
								</button>
							))}
						</div>
					</fieldset>
				</div>
				<p className="mt-2 text-2xs leading-relaxed text-muted-foreground">
					系统已提供窗口材质时优先使用原生效果；减少透明度设置始终优先于此处选择。
				</p>
				<p className="mt-1 text-2xs leading-relaxed text-muted-foreground">
					系统开启「减少动态效果」时，界面动效会停用；主题跟随系统时，切换外观由系统决定。
				</p>
			</section>
			<ExpressionSection />
		</>
	);
}
