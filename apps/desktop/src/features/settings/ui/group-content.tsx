import type { ModelEntry, SettingEntry } from "../../../bridge";
import type { SettingsData } from "../model/settings-data";
import type { SettingsGroupId } from "../model/settings-nav";
import { AgentsSection } from "./agents-section";
import { AppearanceSection } from "./appearance-section";
import { ApprovalSection } from "./approval-section";
import { CapabilitySection } from "./capability-section";
import { DiagnosticsSection } from "./diagnostics-section";
import { GeneralSection } from "./general-section";
import { HooksSection } from "./hooks-section";
import { LoginSection } from "./login-section";
import { McpSection } from "./mcp-section";
import { ModelsSection } from "./models-section";
import { PathRulesSection } from "./path-rules-section";
import { PersonalitySection } from "./personality-section";
import { SettingsList } from "./settings-list";
import { SkillsSection } from "./skills-section";

export function GroupContent({
	group,
	entries,
	models,
	retryModels,
	approvalConfig,
	onChanged,
	onError,
	onOpenConversation,
}: {
	group: SettingsGroupId;
	entries: SettingEntry[];
	models: SettingsData<ModelEntry[]>;
	retryModels: () => void;
	approvalConfig: unknown;
	onChanged: (entry: SettingEntry) => void;
	onError: (message: string | null) => void;
	onOpenConversation: () => void;
}) {
	return (
		<>
			{group === "general" && <GeneralSection />}
			{group === "appearance" && <AppearanceSection />}
			{group === "models" && (
				<>
					<LoginSection onOpenConversation={onOpenConversation} />
					<ModelsSection resource={models} onRetry={retryModels} />
				</>
			)}
			{group === "extensions" && <CapabilitySection />}
			{group === "extensions" && <McpSection />}
			{group === "skills" && <SkillsSection />}
			{group === "assistants" && (
				<>
					<PersonalitySection />
					<AgentsSection />
				</>
			)}
			{group === "permissions" && (
				<>
					<ApprovalSection runtimeConfig={approvalConfig} />
					<PathRulesSection />
					<HooksSection />
				</>
			)}
			{group === "diagnostics" && <DiagnosticsSection />}
			<SettingsList
				title="常用设置"
				entries={entries.filter((item) => item.key !== "tools.approvalMode")}
				onChanged={onChanged}
				onError={onError}
			/>
		</>
	);
}
