import { DownloadRing } from "@minds/ui";
import { isTauriHost } from "../../../bridge";
import type { ApprovalMode, DetectedRuntime, WizardState } from "../model/wizard-state";
import { requiresExtraConfirmation, stepOrdinal } from "../model/wizard-state";
import { InstallCommandBlock } from "./install-command-block";
import { CapabilitiesStep, PreferencesStep } from "./optional-steps";
import { WizardButton, WizardFrame } from "./wizard-frame";

interface WizardStepProps {
	state: WizardState;
	/** Platform used to pick the install command to display. */
	platform: "windows" | "unix";
	installCommandFor: (platform: "windows" | "unix") => string;
	onRetryDetection: () => void;
	onBeginDownload: () => void;
	onAcceptInstalled: () => void;
	onCopyCommand: (command: string) => void;
	onProviderContinue: (configured: boolean) => void;
	onNextOptional: () => void;
	onChooseMode: (mode: ApprovalMode) => void;
	onFinish: () => void;
	onBack: () => void;
	onRetry: () => void;
}

const MODES: readonly { value: ApprovalMode; label: string; description: string }[] = [
	{
		value: "read-only",
		label: "只读",
		description: "允许查看文件，拒绝修改。",
	},
	{
		value: "ask-before-write",
		label: "修改前询问",
		description: "可以读取文件，修改文件或执行命令前会先问你。",
	},
	{
		value: "yolo",
		label: "完全访问",
		description: "允许直接修改文件和执行命令。仅在完全信任的项目中使用。",
	},
];

function StepBody({ state, ...props }: WizardStepProps) {
	const step = stepOrdinal(state);
	switch (state.step) {
		case "detecting":
			return (
				<WizardFrame
					step={step}
					title="检查 AI 引擎"
					description="Minds 会查找本机是否装有 AI 引擎。"
				>
					<div className="flex items-center gap-2.5" aria-busy="true">
						<span className="minds-loading-dot size-2 rounded-full bg-muted-foreground" />
						<span className="text-sm text-muted-foreground">正在查找…</span>
					</div>
					<div className="mt-6">
						<WizardButton variant="secondary" onClick={props.onRetryDetection}>
							重新检测
						</WizardButton>
					</div>
				</WizardFrame>
			);

		case "missing":
			return (
				<WizardFrame
					step={step}
					title="没有找到 AI 引擎"
					description="安装 AI 引擎之后 Minds 才能开始对话。你可以选择下载，也可以手动安装。"
					onBack={props.onBack}
				>
					<div className="flex flex-wrap gap-2">
						<WizardButton onClick={props.onBeginDownload}>下载并安装</WizardButton>
						<WizardButton variant="secondary" onClick={props.onRetryDetection}>
							我已经装好了，重新检测
						</WizardButton>
					</div>

					<InstallCommandBlock
						command={props.installCommandFor(props.platform)}
						onCopy={props.onCopyCommand}
					/>
				</WizardFrame>
			);

		case "version-mismatch":
			return (
				<WizardFrame
					step={step}
					title="AI 引擎版本不匹配"
					description={`本机的 AI 引擎是 ${state.detected?.version ? `v${state.detected.version}` : "未知版本"}，这个版本的 Minds 需要 v${state.detected?.expected ?? "?"}。可以下载匹配的版本，它不会覆盖你自己安装的那份。`}
					onBack={props.onBack}
				>
					{state.detected && <EngineDetails runtime={state.detected} />}
					<div className="mt-5 flex flex-wrap gap-2">
						<WizardButton onClick={props.onBeginDownload}>下载匹配的版本</WizardButton>
						<WizardButton variant="secondary" onClick={props.onRetryDetection}>
							我已经换好了，重新检测
						</WizardButton>
					</div>
				</WizardFrame>
			);

		case "installed":
			return (
				<WizardFrame
					step={step}
					title="AI 引擎已安装"
					description="下载并校验通过，已经可以使用，不需要重启 Minds。"
					onBack={props.onBack}
				>
					{state.detected && <EngineDetails runtime={state.detected} />}
					<div className="mt-6">
						<WizardButton onClick={props.onAcceptInstalled}>继续</WizardButton>
					</div>
				</WizardFrame>
			);

		case "obtaining":
			return (
				<WizardFrame
					step={step}
					title="正在下载 AI 引擎"
					description="下载完成后会自动校验并试运行一次。"
					onBack={props.onBack}
				>
					<div className="flex flex-col items-center gap-3">
						<DownloadRing
							progress={state.progress}
							state={state.progress === null ? "idle" : state.progress >= 1 ? "done" : "loading"}
							label={state.progress === null ? "准备中…" : `${Math.round(state.progress * 100)}%`}
						/>
					</div>
				</WizardFrame>
			);

		case "verifying":
			return (
				<WizardFrame
					step={step}
					title="正在校验"
					description="检查下载的文件是否完整，再试运行一次，确认 AI 引擎能正常连接。"
					onBack={props.onBack}
				>
					<div className="flex items-center gap-2.5" aria-busy="true">
						<span className="minds-loading-dot size-2 rounded-full bg-muted-foreground" />
						<span className="text-sm text-muted-foreground">校验中，马上就好…</span>
					</div>
				</WizardFrame>
			);

		case "configuring": {
			// Discovery counts chat models. It doesn't check account or connection status.
			const models = state.detected?.models ?? 0;
			return (
				<WizardFrame
					step={step}
					title="模型与连接"
					description={
						models > 0
							? `已找到 ${models} 个对话模型，可以直接继续。以后可在「设置 → 模型与连接」里调整。`
							: "暂时没有检测到可用模型。可以稍后在「设置 → 模型与连接」里添加，连接后就能开始对话。"
					}
					onBack={props.onBack}
					actions={
						<>
							<WizardButton variant="secondary" onClick={props.onRetryDetection}>
								重新检查模型
							</WizardButton>
							<WizardButton onClick={() => props.onProviderContinue(models > 0)}>
								{models > 0 ? "继续" : "稍后在设置里配置"}
							</WizardButton>
						</>
					}
				>
					{state.detected && <EngineDetails runtime={state.detected} manualSetup={models === 0} />}
				</WizardFrame>
			);
		}

		case "preferences":
			return <PreferencesStep step={step} onNext={props.onNextOptional} onBack={props.onBack} />;

		case "capabilities":
			return <CapabilitiesStep step={step} onNext={props.onNextOptional} onBack={props.onBack} />;

		case "choosing-mode": {
			const saving = state.approvalPhase === "saving";
			const ready = state.approvalPhase === "ready";
			const confirm = requiresExtraConfirmation(state.approvalMode);
			return (
				<WizardFrame
					step={step}
					title="设置 AI 的操作权限"
					description={
						isTauriHost
							? "新任务将使用这里选定的权限。以后可在「设置 → 权限」里调整。"
							: "当前为浏览器预览，选择不会保存或改变实际权限。"
					}
					onBack={saving ? undefined : props.onBack}
					actions={
						state.approvalPhase === "failed" ? (
							<WizardButton onClick={props.onRetry}>重新读取权限</WizardButton>
						) : (
							<WizardButton
								disabled={!ready}
								onClick={props.onFinish}
								variant={confirm ? "danger" : "primary"}
							>
								{saving ? "正在保存权限…" : confirm ? "确认开启完全访问" : "完成设置"}
							</WizardButton>
						)
					}
				>
					{state.approvalPhase === "loading" && (
						<p role="status" className="text-sm">
							正在读取操作权限…
						</p>
					)}
					{state.approvalPhase === "failed" && (
						<p role="alert" className="mb-3 text-sm text-destructive">
							{state.error}
						</p>
					)}
					{state.originalMode && (
						<fieldset
							disabled={!ready}
							aria-busy={saving}
							className="grid gap-1 disabled:opacity-50"
						>
							<legend className="sr-only">AI 的操作权限</legend>
							{MODES.map((mode) => {
								const selected = state.approvalMode === mode.value;
								return (
									<label
										key={mode.value}
										className="flex cursor-pointer items-start gap-3 rounded-lg p-3 hover:bg-accent active:bg-muted has-checked:bg-muted has-focus-visible:ring-2 has-focus-visible:ring-ring"
									>
										<input
											type="radio"
											name="approval-mode"
											value={mode.value}
											checked={selected}
											onChange={() => props.onChooseMode(mode.value)}
											className="mt-0.5 size-3.5 accent-foreground"
										/>
										<span>
											<span className="block text-sm">{mode.label}</span>
											<span className="mt-0.5 block text-2xs leading-relaxed text-muted-foreground">
												{mode.description}
											</span>
										</span>
									</label>
								);
							})}
						</fieldset>
					)}

					{confirm && ready && (
						<p role="alert" className="mt-3 text-2xs text-destructive">
							开启完全访问后，AI 可以直接修改或删除文件、执行命令。请只在信任的项目中开启。
						</p>
					)}

					{/* R4: the privacy boundary appears before the user commits, not only
					    in the README. It is stated as facts a person can check. */}
					<section className="mt-5">
						<h2 className="text-2xs font-medium">数据边界</h2>
						<ul className="mt-1.5 space-y-1 text-2xs leading-relaxed text-muted-foreground">
							<li>Minds 不做遥测，不上报任何使用数据。</li>
							<li>Minds 读取对话记录和你打开的工作区，AI 修改文件时遵循你的权限设置。</li>
							<li>对话内容由 AI 引擎直接发给你配置的模型服务商，Minds 不中转。</li>
							<li>Minds 会在本地日志中遮盖疑似密钥的内容。详见 README「隐私与数据边界」。</li>
						</ul>
					</section>
				</WizardFrame>
			);
		}

		case "done":
			return (
				<WizardFrame step={step} title="设置完成" description="可以开始新的对话了。">
					{state.detected && <EngineDetails runtime={state.detected} />}
					<p className="mt-4 text-sm">
						新任务的操作权限为<strong>{modeLabel(state.approvalMode)}</strong>
					</p>
				</WizardFrame>
			);

		case "error":
			return (
				<WizardFrame
					step={step}
					title="这一步没有完成"
					description="下面的错误说明了原因。重试会回到出错的那一步，不需要从头开始。"
				>
					<p role="alert" className="rounded-lg border border-destructive/40 p-3 text-sm">
						{state.error ?? "未知错误"}
					</p>
					<div className="mt-6">
						<WizardButton onClick={props.onRetry}>重试</WizardButton>
					</div>
				</WizardFrame>
			);
	}
}

function modeLabel(mode: ApprovalMode): string {
	return MODES.find((entry) => entry.value === mode)?.label ?? mode;
}

function sourceLabel(source: string): string {
	switch (source) {
		case "system-path":
			return "本机安装（系统路径）";
		case "known-location":
			return "本机常用安装目录";
		case "override":
			return "自定义位置";
		case "downloaded":
			return "由 Minds 下载";
		case "synthetic":
			return "浏览器预览";
		default:
			return "未知来源";
	}
}

function EngineDetails({
	runtime,
	manualSetup = false,
}: {
	runtime: DetectedRuntime;
	manualSetup?: boolean;
}) {
	return (
		<details className="text-xs text-muted-foreground">
			<summary className="w-fit cursor-pointer rounded-sm hover:text-foreground active:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
				{manualSetup ? "引擎详情与手动设置" : "引擎详情"}
			</summary>
			<dl className="mt-3 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5">
				<dt>版本</dt>
				<dd className="wrap-anywhere text-foreground">
					{runtime.version ? `v${runtime.version}` : "未知"}
				</dd>
				<dt>来源</dt>
				<dd className="text-foreground">{sourceLabel(runtime.source)}</dd>
				{runtime.path && (
					<>
						<dt>安装路径</dt>
						<dd className="select-text wrap-anywhere font-mono text-foreground">{runtime.path}</dd>
					</>
				)}
			</dl>
			{manualSetup && (
				<p className="mt-3 leading-relaxed">
					也可以在终端运行{" "}
					<code className="select-text rounded bg-code px-1.5 py-0.5 font-mono text-foreground">
						omp setup
					</code>{" "}
					手动设置模型，完成后点「重新检查模型」。
				</p>
			)}
		</details>
	);
}

export function SetupWizard(props: WizardStepProps) {
	return (
		<div key={props.state.step} className="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 py-6">
			<StepBody {...props} />
		</div>
	);
}
