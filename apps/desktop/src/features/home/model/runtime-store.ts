import { create } from "zustand";
import { detectRuntime, isTauriHost, type RuntimeInfoDto } from "../../../bridge";

type RuntimeStatus = "idle" | "loading" | "ready" | "missing" | "error" | "browser";

interface RuntimeState {
	status: RuntimeStatus;
	info: RuntimeInfoDto | null;
	error: string | null;
	load: () => Promise<void>;
}

export const useRuntimeStore = create<RuntimeState>()((set) => ({
	status: "idle",
	info: null,
	error: null,
	load: async () => {
		if (!isTauriHost) {
			set({ status: "browser" });
			return;
		}
		set({ status: "loading" });
		try {
			const info = await detectRuntime();
			set({ info, status: info.available ? "ready" : "missing", error: null });
		} catch (error) {
			set({ status: "error", error: error instanceof Error ? error.message : String(error) });
		}
	},
}));
