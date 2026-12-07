import type { ApprovalMode, DetectedRuntime, WizardState } from "../model/wizard-state";
import { requiresExtraConfirmation } from "../model/wizard-state";
import { WizardButton, WizardFrame } from "./wizard-frame";

const TOTAL_STEPS = 4;

interface WizardStepProps {
	state: WizardState;
	/** Platform used to pick the install command to display. */
	platform: "windows" | "unix";
	installCommandFor: (platform: "windows" | "unix") => string;
	onRetryDetection: () => void;
	onBeginDownload: () => void;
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
					title="检测 Runtime"
					description="Minds 会查找本机的 Oh My Pi Runtime。"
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
					title="没有找到 Runtime"
					description="安装 Oh My Pi 之后 Minds 才能开始对话。可以自动下载，也可以自己运行官方安装命令。"
					onBack={props.onBack}
				>
					<div className="flex flex-wrap gap-2">
						<WizardButton onClick={props.onBeginDownload}>自动下载（推荐）</WizardButton>
						<WizardButton variant="secondary" onClick={props.onRetryDetection}>
							我已经装好了，重新检测
						</WizardButton>
					</div>

					<div className="mt-5 rounded-lg border border-border p-3">
						<div className="text-2xs text-muted-foreground">或手动运行</div>
						<pre className="mt-1.5 overflow-x-auto font-mono text-2xs">
							{props.installCommandFor(props.platform)}
						</pre>
						<button
							type="button"
							className="mt-2 rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={() => props.onCopyCommand(props.installCommandFor(props.platform))}
						>
							复制命令
						</button>
					</div>
				</WizardFrame>
			);

		case "obtaining":
			return (
				<WizardFrame
					step={1}
					total={TOTAL_STEPS}
					title="正在下载 Runtime"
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
					title="配置模型 Provider"
					description="Minds 使用 Runtime 自己的模型配置，不会另存一份。"
					onBack={props.onBack}
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
					<p className="mt-4 text-sm leading-relaxed">
						请在终端运行{" "}
						<code className="rounded bg-code px-1.5 py-0.5 font-mono text-2xs">omp setup</code>{" "}
						完成登录或填入 API key。Minds 不替你保存密钥。
					</p>
					<div className="mt-6 flex flex-wrap gap-2">
						<WizardButton onClick={() => props.onProviderContinue(true)}>已经配置好了</WizardButton>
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
					title="选择审批模式"
					description="之后随时可以在设置里修改。默认只对写操作询问。"
					onBack={props.onBack}
				>
					<fieldset className="grid gap-2">
						<legend className="sr-only">审批模式</legend>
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
							<li>只读 OMP 的会话目录与你打开的工作区；写文件只在你按保存时发生。</li>
							<li>对话内容由 OMP 直接发给你配置的模型 Provider，Minds 不中转。</li>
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
					description="可以开始新的会话了。"
				>
					{state.detected && <DetectedSummary runtime={state.detected} />}
					<p className="mt-4 text-sm">
						当前审批模式：<strong>{modeLabel(state.approvalMode)}</strong>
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
