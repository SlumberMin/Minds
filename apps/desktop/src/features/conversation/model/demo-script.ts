/**
 * Bundled demo script, embedded so the browser preview and the desktop app use
 * exactly the same synthetic timeline as the Rust contract tests.
 */
import demoScript from "@minds/runtime-contract/fixtures/demo-conversation.json";

/** Convenience re-export: the raw JSON shape; validate with `parseEventScript`. */
export const demoEventScript = demoScript;
