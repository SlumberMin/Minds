import demoScript from "@minds/runtime-contract/fixtures/demo-conversation.json";
import interactionsScript from "@minds/runtime-contract/fixtures/interactions.json";
import loginScript from "@minds/runtime-contract/fixtures/login-flow.json";
import markdownScript from "@minds/runtime-contract/fixtures/markdown-showcase.json";

/**
 * Bundled demo scripts, embedded so the browser preview and the desktop app use
 * exactly the same synthetic timelines as the Rust contract tests.
 *
 * These raw JSON shapes are validated with `parseEventScript` before use; a
 * broken fixture fails loudly at startup rather than at replay time.
 */
export const demoEventScript = demoScript;

/** Exercises every interaction variant; selected with `?script=interactions`. */
export const interactionsEventScript = interactionsScript;

/** Streams every supported Markdown construct; `?script=markdown`. */
export const markdownEventScript = markdownScript;

/** Drives an `open-url` login request; `?script=login`. */
export const loginEventScript = loginScript;
