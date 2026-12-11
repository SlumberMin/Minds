/** Shared button looks for interaction cards; tokens only. */
const BASE =
	"minds-pressable inline-flex items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40";

export const BUTTON_PRIMARY = `${BASE} bg-primary text-primary-foreground hover:opacity-90`;
export const BUTTON_SECONDARY = `${BASE} border border-border bg-card hover:bg-accent`;
export const BUTTON_DANGER = `${BASE} border border-destructive/40 text-destructive hover:bg-destructive/10`;
export const BUTTON_GHOST = `${BASE} text-muted-foreground hover:bg-accent hover:text-foreground`;
