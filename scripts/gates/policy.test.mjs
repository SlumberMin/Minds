import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import MindsPolicy from "../../eval/classify.mjs";

// Use the Promptfoo fixtures without a network dependency or evaluating JS
// from a config file. The first invocation can build the Rust runner on CI.
test("production policy routes the offline prompts and preserves their exact text", async () => {
	const suite = Bun.YAML.parse(readFileSync("eval/promptfooconfig.yaml", "utf8"));
	expect(suite.tests.length).toBeGreaterThanOrEqual(12);
	const provider = new MindsPolicy();
	const prefixes = new Set();
	for (const {
		vars: { prompt, kind },
	} of suite.tests) {
		const { output } = await provider.callApi(prompt);
		const row = JSON.parse(output);
		expect(row.prefix.trim()).not.toBe("");
		prefixes.add(row.prefix);
		expect(row.prepared.split(prompt)).toHaveLength(2);
		expect(row.prepared.endsWith(prompt)).toBe(true);
		expect(row.prepared).not.toContain(row.prefix);
		if (prompt.startsWith("/")) {
			expect(row.prepared).toBe(prompt);
			continue;
		}
		expect(row.kind).toBe(kind);
		if (kind === "general") expect(row.prepared).toBe(prompt);
		else expect(row.prepared).toContain(`[${kind}]`);
		if (["review", "explore", "general"].includes(kind)) {
			expect(row.prepared).not.toMatch(/FileChanged|TestsPass|NoUnrelatedChange/);
		}
	}
	expect(prefixes.size).toBe(1);
}, 600_000);
