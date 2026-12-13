import { createContext, useContext, useState } from "react";

/** Virtual rows unmount off screen. Remember only their open keys for this
 * transcript, so remeasuring a returning row doesn't collapse its contents. */
export const DisclosureHistory = createContext<Set<string> | null>(null);

export const OnReveal = createContext<(() => void) | null>(null);

export function useDisclosure(key: string) {
	const onReveal = useContext(OnReveal);
	const history = useContext(DisclosureHistory);
	const [open, setOpen] = useState(() => history?.has(key) ?? false);

	function toggle() {
		if (open) history?.delete(key);
		else {
			onReveal?.();
			history?.add(key);
		}
		setOpen(!open);
	}

	return [open, toggle] as const;
}
