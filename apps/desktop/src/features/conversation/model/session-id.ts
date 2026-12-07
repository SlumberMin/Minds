/**
 * Session ids the host hands to a runtime.
 *
 * OMP accepts only a lowercase UUID on `--session-id` and refuses to start on
 * anything else, so a new conversation gets one of those rather than a readable
 * label. Existing sessions keep the id the runtime itself reported, which is
 * already in the required form.
 */

/**
 * A fresh lowercase UUID v4 for a new conversation.
 *
 * `crypto.randomUUID` needs a secure context; the desktop webview is one, but a
 * preview served over plain http on a LAN address is not, so this falls back to
 * `getRandomValues` rather than throwing while the user clicks "new".
 */
export function newSessionId(): string {
	const crypto = globalThis.crypto;
	if (typeof crypto.randomUUID === "function") return crypto.randomUUID();

	const bytes = crypto.getRandomValues(new Uint8Array(16));
	// RFC 4122 §4.4: version 4, variant 1.
	bytes[6] = ((bytes[6] ?? 0) & 0x0f) | 0x40;
	bytes[8] = ((bytes[8] ?? 0) & 0x3f) | 0x80;
	const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
	return [
		hex.slice(0, 8),
		hex.slice(8, 12),
		hex.slice(12, 16),
		hex.slice(16, 20),
		hex.slice(20, 32),
	].join("-");
}
