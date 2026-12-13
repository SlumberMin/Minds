import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { ModelPicker } from "../../../components/model-picker";
import { WorkspaceSelector } from "./workspace-selector";

it("keeps the full workspace and model accessible when text is clipped", () => {
	const name = "Muse Ember 1.1 Free · OpenCode Zen Free";
	const folder = "workspace-with-a-very-long-name";
	const html = renderToStaticMarkup(
		<>
			<ModelPicker
				sessionId="s"
				model={{
					provider: "magpie",
					modelId: "muse",
					modelName: name,
					thinkingLevel: null,
					thinkingLevels: [],
				}}
			/>
			<WorkspaceSelector cwd={`/projects/${folder}`} onOpenWorkspace={() => {}} />
		</>,
	);
	expect(html).toContain("workbench-folder");
	expect(html).toContain("workbench-model");
	expect(html).toContain('title="/projects/workspace-with-a-very-long-name"');
	expect(html).toContain("Muse Ember 1.1 Free · OpenCode Zen Free · magpie / muse");
	expect(html).toContain("max-w-48 truncate");
});
