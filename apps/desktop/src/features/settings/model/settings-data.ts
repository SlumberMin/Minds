import { useEffect, useState } from "react";
import {
	isTauriHost,
	type ModelEntry,
	modelsSnapshot,
	type SettingEntry,
	settingsSnapshot,
} from "../../../bridge";

export type SettingsData<T> =
	| { status: "loading" }
	| { status: "ready"; data: T }
	| { status: "error"; message: string };

function useResource<T>(read: () => Promise<T>, fallback: T, enabled: boolean) {
	const [result, setResult] = useState<SettingsData<T>>(
		isTauriHost ? { status: "loading" } : { status: "ready", data: fallback },
	);
	const [attempt, setAttempt] = useState(0);

	// biome-ignore lint/correctness/useExhaustiveDependencies: a user retry starts a new request
	useEffect(() => {
		if (!enabled || !isTauriHost) return;
		let current = true;
		void read().then(
			(data) => {
				if (current) setResult({ status: "ready", data });
			},
			(error: unknown) => {
				if (current) setResult({ status: "error", message: String(error) });
			},
		);
		return () => {
			current = false;
		};
	}, [read, enabled, attempt]);

	const retry = () => {
		setResult({ status: "loading" });
		setAttempt((value) => value + 1);
	};
	return { result, setResult, retry };
}

export function useSettingsData(showModels: boolean) {
	const settings = useResource<SettingEntry[]>(settingsSnapshot, [], true);
	const models = useResource<ModelEntry[]>(modelsSnapshot, [], showModels);

	const onChanged = (next: SettingEntry) => {
		settings.setResult((current) =>
			current.status === "ready"
				? {
						status: "ready",
						data: current.data.map((entry) => (entry.key === next.key ? next : entry)),
					}
				: current,
		);
	};

	return { settings, models, onChanged };
}
