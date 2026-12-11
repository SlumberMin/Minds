/**
 * Which installed capability a real tool call belongs to (ADR-0030 §5).
 *
 * Only real calls reach this function, so the label never describes an
 * action that did not happen. Matching is on the tool name the runtime
 * reports: MCP tools carry their server name (e.g. `mcp__anysearch__search`),
 * ego(lite) runs through its `ego-browser` command. Unknown tools get no label.
 */
const RULES: readonly { name: string; verb: string; test: (tool: string) => boolean }[] = [
	{
		name: "ego(lite)",
		verb: "访问网页",
		test: (t) => t.includes("ego-browser") || t.includes("ego_browser"),
	},
	{ name: "AnySearch", verb: "搜索", test: (t) => t.includes("anysearch") },
	{ name: "Context7", verb: "查询文档", test: (t) => t.includes("context7") },
];

export function capabilityLabel(tool: string, input?: unknown): string | null {
	const haystack =
		`${tool} ${typeof input === "string" ? input : JSON.stringify(input ?? "")}`.toLowerCase();
	const rule = RULES.find(
		(r) => r.test(tool.toLowerCase()) || (tool.toLowerCase() === "bash" && r.test(haystack)),
	);
	return rule ? `${rule.name} · ${rule.verb}` : null;
}
