import type { ModelEntry } from "../../../bridge";
import { formatTokens, modelsByProvider } from "../model/settings-model";
import { AgentsSection } from "./agents-section";
import { AppearanceSection } from "./appearance-section";
import { LoginSection } from "./login-section";
import { McpSection } from "./mcp-section";
import { SkillsSection } from "./skills-section";

/** Runtime-backed management surfaces that sit above the raw settings list. */
export function ManagementSections({ models }: { models: ModelEntry[] }) {
	return (
		<>
			<AppearanceSection />
			<section className="border-b border-border px-4 py-4">
				<h2 className="mb-2 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					模型
				</h2>
				<ModelList models={models} />
			</section>
			<LoginSection />
			<McpSection />
			<SkillsSection />
			<AgentsSection />
		</>
	);
}

function ModelList({ models }: { models: ModelEntry[] }) {
	if (models.length === 0) {
		return <p className="text-2xs text-muted-foreground">没有可用的模型。</p>;
	}
	return (
		<div className="space-y-3">
			{modelsByProvider(models).map((group) => (
				<div key={group.provider}>
					<p className="mb-1 font-mono text-2xs text-muted-foreground">{group.provider}</p>
					<ul className="space-y-0.5">
						{group.models.map((model) => (
							<li
								key={model.selector}
								className="flex items-center gap-3 rounded-md px-2 py-1 text-2xs hover:bg-accent/50"
							>
								<span className="min-w-0 flex-1 truncate font-mono">{model.name || model.id}</span>
								{model.reasoning && (
									<span className="shrink-0 text-muted-foreground" title="支持推理档位">
										{model.thinking.join("/") || "推理"}
									</span>
								)}
								<span className="w-14 shrink-0 text-right text-muted-foreground">
									{formatTokens(model.contextWindow)}
								</span>
								<span className="w-20 shrink-0 text-right text-muted-foreground">
									{model.input.includes("image") ? "文本+图像" : "文本"}
								</span>
							</li>
						))}
					</ul>
				</div>
			))}
		</div>
	);
}
