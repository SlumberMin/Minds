import { Button } from "@minds/ui";
import { useState } from "react";
import { markTourSeen } from "../model/tour-state";

/**
 * First-run tutorial: what Minds is and the one path a task follows, shown
 * before the setup wizard and re-openable from settings once setup is done.
 * Plain pages with a step indicator — the setup wizard does the real work
 * afterwards. A replay passes `doneLabel`, since finishing it returns to the
 * workbench rather than starting a setup that already happened.
 */
const PAGES: readonly { title: string; body: string; points: readonly string[] }[] = [
	{
		title: "欢迎使用 Minds",
		body: "把一个文件夹交给助手，再告诉它你想做什么。你可以从“帮我整理这份项目的使用说明”开始。",
		points: [
			"在同一个窗口里对话、查看文件和比较修改",
			"模型服务由你选择，发送前请留意项目中是否有私密内容",
		],
	},
	{
		title: "按你的习惯设置助手",
		body: "首次设置会检查电脑上的 AI 引擎和模型。已有配置可以沿用，缺少引擎时可以选择下载。",
		points: [
			"想让回复更短，或多讲一点原因？可以选择回复风格",
			"网页搜索等能力按需安装，也可以先跳过",
		],
	},
	{
		title: "从一个问题开始",
		body: "选择文件夹，写下任务，按 Enter 发送。顶栏会告诉你助手在做什么，有需要确认的事也会在这里提醒你。",
		points: [
			"向上翻看历史会暂停跟随，回到底部继续看新回复",
			"点击活动摘要可以查看读过哪些文件、运行过哪些命令",
		],
	},
	{
		title: "检查助手做了什么",
		body: "对话按工作区整理。想知道哪一步出了问题，打开「运行记录」。需要查看或单独使用某个工具，可以去「工具箱」。",
		points: [
			"右上角可以查看当前对话的权限，注意哪些更改要等到新任务才生效",
			"助手修改文件后，可以在工作区查看差异并运行检查",
		],
	},
];

export function WelcomeTour({
	onDone,
	doneLabel,
}: {
	onDone: () => void;
	/** Label for the last page's button; defaults to the first-run wording. */
	doneLabel?: string;
}) {
	const [index, setIndex] = useState(0);
	const page = PAGES[index] ?? PAGES[0];
	const last = index === PAGES.length - 1;
	const finish = (): void => {
		markTourSeen();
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
						{last ? (doneLabel ?? "开始设置") : "下一步"}
					</Button>
				</div>
			</section>
		</div>
	);
}
