/**
 * The model catalog, read once and shared.
 *
 * The header picker and the command palette both need the same list, and the
 * snapshot costs a runtime round trip. One store means the first place to ask
 * pays for it and every other place is instant.
 */
import { create } from "zustand";
import { isTauriHost, type ModelEntry, modelsSnapshot } from "../../../bridge";

interface ModelsState {
	models: ModelEntry[];
	/** True once an answer arrived, successfully or not. */
	loaded: boolean;
	loading: boolean;
	error: string | null;
	load: () => Promise<void>;
}

export const useModelsStore = create<ModelsState>()((set, get) => ({
	models: [],
	loaded: false,
	loading: false,
	error: null,

	load: async () => {
		if (!isTauriHost) {
			// The browser preview has no runtime catalog to read.
			set({ loaded: true });
			return;
		}
		if (get().loading) return;
		set({ loading: true, error: null });
		try {
			set({ models: await modelsSnapshot(), loaded: true, loading: false });
		} catch (failure) {
			set({
				error: failure instanceof Error ? failure.message : String(failure),
				loaded: true,
				loading: false,
			});
		}
	},
}));
