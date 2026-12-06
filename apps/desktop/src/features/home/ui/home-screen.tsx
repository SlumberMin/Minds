import { useEffect } from "react";
import { useRuntimeStore } from "../model/runtime-store";

const INSTALL_HINT = "irm https://omp.sh/install.ps1 | iex";

function StatusDot({ tone }: { tone: "ok" | "pending" | "bad" }) {
	const className =
		tone === "ok"
			? "bg-primary"
			: tone === "pending"
				? "bg-muted-foreground/50"
				: "bg-destructive/70";
	return <span className={`inline-block size-2 rounded-full ${className}`} />;
}

function RuntimeCard() {
	const status = useRuntimeStore((state) => state.status);
	const info = useRuntimeStore((state) => state.info);
	const error = useRuntimeStore((state) => state.error);

	return (
		<section className="glass-float rounded-2xl p-5">
			<header className="flex items-center gap-2">
				<h2 className="text-sm font-medium">OMP Runtime</h2>
				<span className="text-2xs text-muted-foreground">
					{status === "loading" ? "检测中…" : ""}
				</span>
			</header>

			{status === "ready" && info && (
				<div className="mt-3 space-y-1.5">
					<div className="flex items-center gap-2">
						<StatusDot tone="ok" />
						<span className="text-sm">
							已找到 {info.version ? `v${info.version}` : "（版本未知）"}
						</span>
					</div>
					<dl className="ml-4 space-y-1 text-2xs text-muted-foreground">
						<div className="truncate">
							路径 <code className="font-mono">{info.path}</code>
						</div>
						<div>来源 {info.source}</div>
					</dl>
				</div>
			)}

			{status === "missing" && (
				<div className="mt-3 space-y-2">
					<div className="flex items-center gap-2">
						<StatusDot tone="bad" />
						<span className="text-sm">未检测到 OMP</span>
					</div>
					<p className="ml-4 text-2xs leading-relaxed text-muted-foreground">
						安装后重启 Minds 即可。也可用环境变量 <code className="font-mono">MINDS_OMP_BIN</code>{" "}
						指定二进制路径。
					</p>
					<code className="ml-4 inline-block rounded-md bg-code px-2 py-1 font-mono text-2xs">
						{INSTALL_HINT}
					</code>
				</div>
			)}

			{status === "error" && (
				<div className="mt-3 flex items-center gap-2">
					<StatusDot tone="bad" />
					<span className="text-sm">检测失败：{error}</span>
				</div>
			)}

			{status === "browser" && (
				<div className="mt-3 flex items-center gap-2">
					<StatusDot tone="pending" />
					<span className="text-sm text-muted-foreground">浏览器预览模式（桌面端可用）</span>
				</div>
			)}
		</section>
	);
}

function PhaseCard() {
	return (
		<section className="glass-float rounded-2xl p-5">
			<h2 className="text-sm font-medium">路线图</h2>
			<div className="mt-3 space-y-1.5 text-2xs leading-relaxed text-muted-foreground">
				<p>
					Phase
					0（奠基）已完成：三项目研究、架构设计、迁移计划与工程规范已入库，应用骨架通过质量门禁。
				</p>
				<p>下一步为 Phase 1（Runtime 脊柱）：打通「发问 → 流式回答 → 中止」。</p>
				<p className="text-foreground">
					迁移计划待确认后执行 —— 见 docs/process/migration-plan.md。
				</p>
			</div>
		</section>
	);
}

export function HomeScreen() {
	const load = useRuntimeStore((state) => state.load);

	useEffect(() => {
		void load();
	}, [load]);

	return (
		<div className="mx-auto max-w-3xl px-8 py-10">
			<h1 className="text-3xl font-semibold tracking-tight">One Workspace. Many Minds.</h1>
			<p className="mt-2 max-w-xl text-sm leading-relaxed text-muted-foreground">
				Minds 是一个 AI Agent 桌面工作台，以 Oh My Pi 为底层 Runtime。当前为 Phase 0
				骨架：主题、设计 token 与 Runtime 检测已就绪。
			</p>

			<div className="mt-8 grid grid-cols-1 gap-4 md:grid-cols-2">
				<RuntimeCard />
				<PhaseCard />
			</div>
		</div>
	);
}
