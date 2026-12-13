import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { PolicyFacts } from "./turn-inspector";

it("distinguishes supplied hints, unverified claims and measured checks", () => {
	const html = renderToStaticMarkup(
		<PolicyFacts
			data={{
				kind: "implement",
				turnId: "t",
				model: { provider: "p", modelId: "example", selected: true },
				inherited: false,
				capabilities: ["anysearch"],
				expected: ["TestsPass", "FileChanged"],
				addedTokens: 48,
				sources: [{ name: "memory:project", tokens: 12, kept: 1, dropped: 2 }],
				verdicts: [{ claim: "FileChanged", status: "satisfied", detail: "本轮 Git 变更 1 个文件" }],
			}}
		/>,
	);
	expect(html).toContain("不代表已调用");
	expect(html).toContain("暂无证据");
	expect(html).toContain("本轮 Git 变更 1 个文件");
	expect(html).toContain("项目记忆");
	expect(html).toContain("与本会话所选模型一致");
});
