import { useState } from "react";
import {
	type AppearancePrefs,
	type GlassStrength,
	readAppearance,
	writeAppearance,
} from "../model/appearance";

const STRENGTHS: { value: GlassStrength; label: string }[] = [
	{ value: "subtle", label: "轻微" },
	{ value: "balanced", label: "标准" },
	{ value: "vivid", label: "强烈" },
];

/**
 * Minds' own material preference. Theme (light/dark/system) lives in OMP and
 * is switched from the top bar; this only decides how much glass to draw.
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

	const buttonClass = (selected: boolean) =>
		`rounded-md border px-2 py-0.5 text-2xs disabled:opacity-40 ${
			selected
				? "border-border bg-primary text-primary-foreground"
				: "border-border text-muted-foreground hover:bg-accent"
		}`;

	return (
		<section className="border-b border-border px-4 py-4" aria-label="外观">
			<h2 className="mb-2 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				外观
			</h2>
			<div className="space-y-2">
				<fieldset className="flex items-center gap-2">
					<legend className="w-16 shrink-0 text-2xs text-muted-foreground">材质</legend>
					<div className="flex gap-1">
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
					<legend className="w-16 shrink-0 text-2xs text-muted-foreground">玻璃程度</legend>
					<div className="flex gap-1">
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
		</section>
	);
}
