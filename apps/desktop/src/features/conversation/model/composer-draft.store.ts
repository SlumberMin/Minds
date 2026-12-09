import { create } from "zustand";

interface ComposerDrafts {
	drafts: Record<string, string>;
	setDraft: (session: string, draft: string) => void;
}

export const useComposerDraftStore = create<ComposerDrafts>()((set) => ({
	drafts: {},
	setDraft: (session, draft) =>
		set(({ drafts }) => {
			if (draft) return { drafts: { ...drafts, [session]: draft } };
			if (!(session in drafts)) return { drafts };
			const next = { ...drafts };
			delete next[session];
			return { drafts: next };
		}),
}));
