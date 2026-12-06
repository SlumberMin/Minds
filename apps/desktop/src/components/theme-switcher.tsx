import { type ThemeMode, useThemeStore } from "@minds/ui";
import { Monitor, Moon, Sun } from "lucide-react";

const MODES: readonly { value: ThemeMode; icon: typeof Sun; label: string }[] = [
	{ value: "light", icon: Sun, label: "亮色" },
	{ value: "dark", icon: Moon, label: "暗色" },
	{ value: "system", icon: Monitor, label: "系统" },
];

export function ThemeSwitcher() {
	const mode = useThemeStore((state) => state.mode);
	const setMode = useThemeStore((state) => state.setMode);

	return (
		<fieldset
			aria-label="主题"
			className="m-0 flex min-w-0 items-center gap-0.5 rounded-lg border border-border bg-card p-0.5"
		>
			{MODES.map(({ value, icon: Icon, label }) => (
				<button
					key={value}
					type="button"
					aria-pressed={mode === value}
					title={label}
					onClick={() => {
						setMode(value);
					}}
					className={`rounded-md p-1.5 transition-colors ${
						mode === value
							? "bg-secondary text-secondary-foreground"
							: "text-muted-foreground hover:text-foreground"
					}`}
				>
					<Icon size={14} strokeWidth={1.5} />
				</button>
			))}
		</fieldset>
	);
}
