import type { ApprovalMode, DetectedRuntime, WizardState } from "../model/wizard-state";
import { requiresExtraConfirmation } from "../model/wizard-state";
import { InstallCommandBlock } from "./install-command-block";
import { WizardButton, WizardFrame } from "./wizard-frame";

const TOTAL_STEPS = 4;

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
	onChooseMode: (mode: ApprovalMode) => void;
	onFinish: () => void;
	onBack: () => void;
	onRetry: () => void;
}

const MODES: readonly { value: ApprovalMode; label: string; description: string }[] = [
	{
		value: "read-only",
		label: "只读",
		description: "任何写操作都拒绝。最安全，但对多数任务不可用。",
	},
	{
		value: "ask-before-write",
		label: "写操作需审批",
		description: "读取自由；写入、执行命令前先问你。推荐。",
	},
	{
		value: "yolo",
		label: "全部放行",
		description: "工具调用不再询问。只在隔离环境或完全信任的仓库里使用。",
	},
];

function StepBody({ state, ...props }: WizardStepProps) {
	switch (state.step) {
		case "detecting":
			return (
				<WizardFrame
					step={1}
					total={TOTAL_STEPS}
					title="检查 AI 引擎"
					description="Minds 会查找本机是否装有 AI 引擎。"
				>
					<div className="flex items-center gap-2.5" aria-busy="true">
						<span className="size-2 animate-pulse rounded-full bg-muted-foreground" />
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
					step={1}
					total={TOTAL_STEPS}
					title="没有找到 AI 引擎"
					description="安装 AI 引擎之后 Minds 才能开始对话。可以自动下载，也可以自己运行官方安装命令。"
					onBack={props.onBack}
				>
					<div className="flex flex-wrap gap-2">
						<WizardButton onClick={props.onBeginDownload}>自动下载（推荐）</WizardButton>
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
					step={1}
					total={TOTAL_STEPS}
					title="AI 引擎版本不匹配"
					description={`本机的 AI 引擎是 ${state.detected?.version ? `v${state.detected.version}` : "未知版本"}，这个版本的 Minds 需要 v${state.detected?.expected ?? "?"}。可以下载匹配的版本，它不会覆盖你自己安装的那份。`}
					onBack={props.onBack}
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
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
					step={1}
					total={TOTAL_STEPS}
					title="AI 引擎已安装"
					description="下载并校验通过，已经可以使用，不需要重启 Minds。"
					onBack={props.onBack}
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
					<div className="mt-6">
						<WizardButton onClick={props.onAcceptInstalled}>继续</WizardButton>
					</div>
				</WizardFrame>
			);

		case "obtaining":
			return (
				<WizardFrame
					step={1}
					total={TOTAL_STEPS}
					title="正在下载 AI 引擎"
					description="下载完成后会自动校验并试运行一次。"
					onBack={props.onBack}
				>
					<div
						role="progressbar"
						aria-valuemin={0}
						aria-valuemax={100}
						aria-valuenow={Math.round((state.progress ?? 0) * 100)}
						className="h-1 w-full overflow-hidden rounded-full bg-border"
					>
						<div
							className="h-full bg-primary transition-[width] duration-300 motion-reduce:transition-none"
							style={{ width: `${Math.round((state.progress ?? 0) * 100)}%` }}
						/>
					</div>
					<p className="mt-2 text-2xs text-muted-foreground">
						{state.progress === null ? "准备中…" : `${Math.round(state.progress * 100)}%`}
					</p>
				</WizardFrame>
			);

		case "verifying":
			return (
				<WizardFrame
					step={1}
					total={TOTAL_STEPS}
					title="正在校验"
					description="校验文件哈希并试运行一次，确认可以正常握手。"
					onBack={props.onBack}
				>
					<div className="flex items-center gap-2.5" aria-busy="true">
						<span className="size-2 animate-pulse rounded-full bg-muted-foreground" />
						<span className="text-sm text-muted-foreground">校验中，马上就好…</span>
					</div>
				</WizardFrame>
			);

		case "configuring":
			return (
				<WizardFrame
					step={2}
					total={TOTAL_STEPS}
					title="连接模型服务商"
					description="Minds 直接使用 AI 引擎里已配置好的模型，不会另存一份。"
					onBack={props.onBack}
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
					{state.detected && state.detected.models > 0 ? (
						<p className="mt-4 text-sm leading-relaxed">
							AI 引擎里已有 {state.detected.models} 个可用模型。
						</p>
					) : (
						<p role="alert" className="mt-4 text-sm leading-relaxed text-destructive">
							AI 引擎还没有连上任何模型，对话会失败。
						</p>
					)}
					<p className="mt-4 text-sm leading-relaxed">
						请在终端运行{" "}
						<code className="rounded bg-code px-1.5 py-0.5 font-mono text-2xs">omp setup</code>{" "}
						完成登录或填入 API key。Minds 不替你保存密钥。
					</p>
					<div className="mt-6 flex flex-wrap gap-2">
						<WizardButton onClick={() => props.onProviderContinue(true)}>已经配置好了</WizardButton>
						<WizardButton variant="secondary" onClick={props.onRetryDetection}>
							重新检查模型
						</WizardButton>
						<WizardButton variant="secondary" onClick={() => props.onProviderContinue(false)}>
							稍后在设置里配置
						</WizardButton>
					</div>
				</WizardFrame>
			);

		case "choosing-mode":
			return (
				<WizardFrame
					step={3}
					total={TOTAL_STEPS}
					title="设置 AI 的操作权限"
					description="之后随时可以在设置里修改。默认写入文件前会先问你。"
					onBack={props.onBack}
				>
					<fieldset className="grid gap-2">
						<legend className="sr-only">AI 的操作权限</legend>
						{MODES.map((mode) => {
							const selected = state.approvalMode === mode.value;
							return (
								<label
									key={mode.value}
									className={
										selected
											? "flex cursor-pointer items-start gap-3 rounded-lg border border-primary p-3"
											: "flex cursor-pointer items-start gap-3 rounded-lg border border-border p-3 hover:bg-accent"
									}
								>
									<input
										type="radio"
										name="approval-mode"
										value={mode.value}
										checked={selected}
										onChange={() => props.onChooseMode(mode.value)}
										className="mt-0.5 size-3.5 accent-primary"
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

					{requiresExtraConfirmation(state.approvalMode) && (
						<p role="alert" className="mt-3 text-2xs text-destructive">
							全部放行意味着工具可以在无人确认的情况下修改文件和执行命令。
						</p>
					)}

					{/* R4: the privacy boundary appears before the user commits, not only
					    in the README. It is stated as facts a person can check. */}
					<section className="mt-5 rounded-lg border border-border p-3">
						<h2 className="text-2xs font-medium">数据边界</h2>
						<ul className="mt-1.5 space-y-1 text-2xs leading-relaxed text-muted-foreground">
							<li>Minds 不做遥测，不上报任何使用数据。</li>
							<li>只读 AI 引擎的对话记录与你打开的工作区；写文件只在你按保存时发生。</li>
							<li>对话内容由 AI 引擎直接发给你配置的模型服务商，Minds 不中转。</li>
							<li>本地日志会按形状脱敏疑似密钥。详见 README「隐私与数据边界」。</li>
						</ul>
					</section>

					<div className="mt-6">
						<WizardButton
							onClick={props.onFinish}
							variant={requiresExtraConfirmation(state.approvalMode) ? "danger" : "primary"}
						>
							{requiresExtraConfirmation(state.approvalMode) ? "仍然选择全部放行" : "完成设置"}
						</WizardButton>
					</div>
				</WizardFrame>
			);

		case "done":
			return (
				<WizardFrame
					step={4}
					total={TOTAL_STEPS}
					title="设置完成"
					description="可以开始新的对话了。"
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
					<p className="mt-4 text-sm">
						当前操作权限：<strong>{modeLabel(state.approvalMode)}</strong>
					</p>
				</WizardFrame>
			);

		case "error":
			return (
				<WizardFrame
					step={state.failedStep ? Math.max(1, Math.min(3, ordinalOf(state.failedStep))) : 1}
					total={TOTAL_STEPS}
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

function ordinalOf(step: WizardState["step"]): number {
	switch (step) {
		case "configuring":
			return 2;
		case "choosing-mode":
			return 3;
		case "done":
			return 4;
		default:
			return 1;
	}
}

function modeLabel(mode: ApprovalMode): string {
	return MODES.find((entry) => entry.value === mode)?.label ?? mode;
}

function DetectedSummary({ runtime }: { runtime: DetectedRuntime }) {
	return (
		<dl className="rounded-lg border border-border p-3 text-2xs">
			<div className="flex justify-between gap-4">
				<dt className="text-muted-foreground">版本</dt>
				<dd className="font-mono">{runtime.version ? `v${runtime.version}` : "未知"}</dd>
			</div>
			<div className="mt-1 flex justify-between gap-4">
				<dt className="text-muted-foreground">来源</dt>
				<dd className="font-mono">{runtime.source}</dd>
			</div>
			{runtime.path && (
				<div className="mt-1 flex justify-between gap-4">
					<dt className="shrink-0 text-muted-foreground">路径</dt>
					<dd className="truncate font-mono">{runtime.path}</dd>
				</div>
			)}
		</dl>
	);
}

export function SetupWizard(props: WizardStepProps) {
	return (
		<div className="flex flex-1 items-center justify-center px-6 py-10">
			<StepBody {...props} />
		</div>
	);
}
