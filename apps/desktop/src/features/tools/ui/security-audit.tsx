import { Shield, ShieldAlert, ShieldCheck } from "lucide-react";
import { useMemo, useState } from "react";

import { useToolsStore } from "../model/tools-store";

import type { BadgeTone } from "./kit";
import { Badge, EmptyState, Page, PageHeader, Section, StatCard } from "./kit";

type Risk = "none" | "low" | "medium" | "high" | "critical";

interface SecurityFinding {
	id: string;
	risk: Risk;
	category: string;
	description: string;
	recommendation: string;
}

function analyzeToolSecurity(tool: {
	annotations: {
		requiresAdmin?: boolean;
		destructiveHint?: boolean;
		openWorldHint?: boolean;
		requiresScreenCapture?: boolean;
		requiresInputControl?: boolean;
	};
}): SecurityFinding[] {
	const a = tool.annotations;
	const findings: SecurityFinding[] = [];
	if (a.requiresAdmin)
		findings.push({
			id: "REQ_ADMIN",
			risk: "high",
			category: "权限",
			description: "需要管理员权限",
			recommendation: "确认是否真的需要管理员权限",
		});
	if (a.destructiveHint)
		findings.push({
			id: "DESTRUCTIVE",
			risk: "medium",
			category: "数据",
			description: "执行破坏性操作",
			recommendation: "确保有确认机制和回滚能力",
		});
	if (a.openWorldHint)
		findings.push({
			id: "OPEN_WORLD",
			risk: "medium",
			category: "网络",
			description: "可以访问外部网络",
			recommendation: "审查网络访问是否必要",
		});
	if (a.requiresScreenCapture)
		findings.push({
			id: "SCREEN_CAPTURE",
			risk: "high",
			category: "隐私",
			description: "需要屏幕捕获权限",
			recommendation: "确认屏幕捕获是否必要",
		});
	if (a.requiresInputControl)
		findings.push({
			id: "INPUT_CONTROL",
			risk: "high",
			category: "安全",
			description: "可以控制输入设备",
			recommendation: "确认输入控制是否必要",
		});
	return findings;
}

const RISK_ORDER: Risk[] = ["none", "low", "medium", "high", "critical"];

const RISK_META: Record<Risk, { label: string; tone: BadgeTone }> = {
	none: { label: "无风险", tone: "muted" },
	low: { label: "低风险", tone: "muted" },
	medium: { label: "中风险", tone: "neutral" },
	high: { label: "高风险", tone: "danger" },
	critical: { label: "严重", tone: "danger" },
};

function maxRisk(findings: SecurityFinding[]): Risk {
	return findings.reduce<Risk>(
		(max, f) => (RISK_ORDER.indexOf(f.risk) > RISK_ORDER.indexOf(max) ? f.risk : max),
		"none",
	);
}

export function SecurityAudit() {
	const tools = useToolsStore((s) => s.tools);
	const [selectedToolId, setSelectedToolId] = useState<string | null>(null);

	const audits = useMemo(
		() =>
			tools.map((tool) => {
				const findings = analyzeToolSecurity(tool);
				return { tool, findings, risk: maxRisk(findings) };
			}),
		[tools],
	);

	const selected = audits.find((a) => a.tool.id === selectedToolId);
	const totalFindings = audits.reduce((sum, a) => sum + a.findings.length, 0);
	const highRiskCount = audits.reduce(
		(sum, a) => sum + a.findings.filter((f) => f.risk === "high" || f.risk === "critical").length,
		0,
	);

	return (
		<div className="flex h-full min-h-0 flex-1">
			<aside className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex flex-col gap-0.5 border-b px-4 py-3">
					<h2 className="text-sm font-semibold tracking-tight">安全</h2>
					<p className="text-2xs text-muted-foreground">基于工具注解的静态风险审计</p>
					<p className="text-2xs text-muted-foreground">基于声明的静态评估，不代表运行时防护。</p>
				</div>
				{audits.length === 0 ? (
					<p className="p-4 text-center text-xs text-muted-foreground">暂无工具</p>
				) : (
					<ul className="flex flex-1 flex-col gap-0.5 overflow-y-auto p-2">
						{audits.map(({ tool, risk }) => {
							const active = selectedToolId === tool.id;
							return (
								<li key={tool.id}>
									<button
										type="button"
										onClick={() => setSelectedToolId(tool.id)}
										aria-current={active ? "true" : undefined}
										className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
											active
												? "bg-[var(--tint-soft)] font-medium text-[var(--tint)]"
												: "hover:bg-accent"
										}`}
									>
										<span className="min-w-0 flex-1 truncate">{tool.name}</span>
										{risk !== "none" && (
											<Badge tone={RISK_META[risk].tone}>{RISK_META[risk].label}</Badge>
										)}
									</button>
								</li>
							);
						})}
					</ul>
				)}
			</aside>

			<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
				{!selected ? (
					<Page>
						<PageHeader title="安全概览" description="从左侧选择工具查看具体发现与建议。" />
						<div className="grid grid-cols-3 gap-3">
							<StatCard
								label="已审计"
								value={audits.length}
								icon={<Shield size={14} aria-hidden="true" />}
							/>
							<StatCard
								label="发现"
								value={totalFindings}
								icon={<ShieldCheck size={14} aria-hidden="true" />}
							/>
							<StatCard
								label="高风险"
								value={highRiskCount}
								tone={highRiskCount > 0 ? "danger" : "default"}
								icon={<ShieldAlert size={14} aria-hidden="true" />}
							/>
						</div>
					</Page>
				) : (
					<Page>
						<PageHeader
							title={selected.tool.name}
							description={selected.tool.description}
							actions={
								<Badge tone={RISK_META[selected.risk].tone}>{RISK_META[selected.risk].label}</Badge>
							}
						/>
						{selected.findings.length === 0 ? (
							<EmptyState
								icon={<ShieldCheck size={18} aria-hidden="true" />}
								title="未发现安全问题"
								description="该工具未声明任何高敏感能力。"
							/>
						) : (
							selected.findings.map((f) => (
								<Section
									key={f.id}
									title={f.category}
									icon={<ShieldAlert size={13} aria-hidden="true" />}
									actions={<Badge tone={RISK_META[f.risk].tone}>{RISK_META[f.risk].label}</Badge>}
								>
									<p className="text-sm">{f.description}</p>
									<p className="text-xs text-muted-foreground">建议：{f.recommendation}</p>
								</Section>
							))
						)}
					</Page>
				)}
			</div>
		</div>
	);
}
