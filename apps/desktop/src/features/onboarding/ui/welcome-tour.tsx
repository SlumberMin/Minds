import { Button } from "@minds/ui";
import { useState } from "react";

/**
 * First-run tutorial: what Minds is and the one path a task follows, shown
 * before the setup wizard and re-openable from the workbench. Plain pages with
 * a step indicator — the setup wizard does the real work afterwards.
 */
const SEEN_KEY = "minds.onboarding.seen";

const PAGES: readonly { title: string; body: string; points: readonly string[] }[] = [
	{
		title: "欢迎使用 Minds",
		body: "Minds 是 AI 编程助手的桌面工作台：你描述任务，AI 在你的项目里读代码、改文件、跑命令，每一步你都看得见、管得住。",
		points: ["对话、文件、Diff、终端在同一个窗口", "不做遥测，对话直接发给你配置的模型服务商"],
	},
	{
		title: "第一步：准备 AI 引擎和模型",
		body: "接下来的设置会检查本机有没有 AI 引擎（OMP），没有就自动下载并校验；然后连接一个模型服务商。",
		points: [
			"自动下载匹配版本，不覆盖你自己装的那份",
			"在终端运行 omp setup 登录或填 API key，Minds 不保存密钥",
		],
	},
	{
		title: "第二步：打开项目，开始任务",
		body: "在工作台选「打开项目」，任务就在这个文件夹里运行。写下你想完成的事，按 Enter 发送。",
		points: ["Ctrl+K 打开命令面板，Ctrl+N 新建任务", "顶栏显示当前项目、模型和会话状态"],
	},
	{
		title: "第三步：审批、查看改动、验证",
		body: "AI 要写文件或执行命令时会先问你。每回合结束有改动卡：查看 Diff、运行检查、从历史恢复。",
		points: [
			"批准写入前会自动给原文件存快照",
			"工作区「检查」页运行项目自带的 test / lint，结果按真实退出码判断",
		],
	},
];

export function tourSeen(): boolean {
	try {
		return localStorage.getItem(SEEN_KEY) === "1";
	} catch {
		return true;
	}
}

function markSeen(): void {
	try {
		localStorage.setItem(SEEN_KEY, "1");
	} catch {
		// Storage may be unavailable; the tour simply shows again next time.
	}
}

export function WelcomeTour({ onDone }: { onDone: () => void }) {
	const [index, setIndex] = useState(0);
	const page = PAGES[index] ?? PAGES[0];
	const last = index === PAGES.length - 1;
	const finish = (): void => {
		markSeen();
		onDone();
	};
	if (!page) return null;

	return (
		<div className="flex flex-1 items-center justify-center px-6 py-10">
			<section aria-label="新手教程" className="glass-card mx-auto w-full max-w-xl rounded-2xl p-6">
				<ol
					className="flex items-center gap-1.5"
					aria-label={`第 ${index + 1} 页，共 ${PAGES.length} 页`}
				>
					{PAGES.map((entry, position) => (
						<li
							key={entry.title}
							aria-current={position === index ? "step" : undefined}
							className={
								position <= index
									? "h-0.5 flex-1 rounded-full bg-primary"
									: "h-0.5 flex-1 rounded-full bg-border"
							}
						/>
					))}
				</ol>
				<h1 className="mt-6 text-xl font-semibold tracking-tight">{page.title}</h1>
				<p className="mt-2 text-sm leading-relaxed text-muted-foreground">{page.body}</p>
				<ul className="mt-4 space-y-1.5 text-sm">
					{page.points.map((point) => (
						<li key={point} className="flex gap-2">
							<span aria-hidden="true" className="mt-2 size-1.5 shrink-0 rounded-full bg-primary" />
							<span>{point}</span>
						</li>
					))}
				</ul>
				<div className="mt-8 flex items-center gap-2">
					<Button variant="ghost" onClick={finish}>
						跳过教程
					</Button>
					<span className="flex-1" />
					{index > 0 && <Button onClick={() => setIndex(index - 1)}>上一步</Button>}
					<Button
						variant="primary"
						size="lg"
						onClick={() => (last ? finish() : setIndex(index + 1))}
					>
						{last ? "开始设置" : "下一步"}
					</Button>
				</div>
			</section>
		</div>
	);
}
