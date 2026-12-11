import { Shield, ShieldAlert, ShieldCheck } from "lucide-react";
import { useMemo, useState } from "react";

import { useToolsStore } from "../model/tools-store";

interface SecurityFinding {
	id: string;
	risk: "none" | "low" | "medium" | "high" | "critical";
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
	dependencies: string[];
}): SecurityFinding[] {
	const findings: SecurityFinding[] = [];

	if (tool.annotations.requiresAdmin) {
		findings.push({
			id: "REQ_ADMIN",
			risk: "high",
			category: "权限",
			description: "需要管理员权限",
			recommendation: "确认是否真的需要管理员权限",
		});
	}

	if (tool.annotations.destructiveHint) {
		findings.push({
			id: "DESTRUCTIVE",
			risk: "medium",
			category: "数据",
			description: "执行破坏性操作",
			recommendation: "确保有确认机制和回滚能力",
		});
	}

	if (tool.annotations.openWorldHint) {
		findings.push({
			id: "OPEN_WORLD",
			risk: "medium",
			category: "网络",
			description: "可以访问外部网络",
			recommendation: "审查网络访问是否必要",
		});
	}

	if (tool.annotations.requiresScreenCapture) {
		findings.push({
			id: "SCREEN_CAPTURE",
			risk: "high",
			category: "隐私",
			description: "需要屏幕捕获权限",
			recommendation: "确认屏幕捕获是否必要",
		});
	}

	if (tool.annotations.requiresInputControl) {
		findings.push({
			id: "INPUT_CONTROL",
			risk: "high",
			category: "安全",
			description: "可以控制输入设备",
			recommendation: "确认输入控制是否必要",
		});
	}

	return findings;
}

const RISK_COLORS = {
	none: "text-green-600",
	low: "text-blue-600",
	medium: "text-yellow-600",
	high: "text-orange-600",
	critical: "text-red-600",
};

const RISK_LABELS = {
	none: "无风险",
	low: "低风险",
	medium: "中风险",
	high: "高风险",
	critical: "严重",
};

export function SecurityAudit() {
	const tools = useToolsStore((s) => s.tools);
	const [selectedToolId, setSelectedToolId] = useState<string | null>(null);

	const audits = useMemo(() => {
		return tools.map((tool) => ({
			tool,
			findings: analyzeToolSecurity(tool),
		}));
	}, [tools]);

	const selectedAudit = audits.find((a) => a.tool.id === selectedToolId);

	const totalFindings = audits.reduce((sum, a) => sum + a.findings.length, 0);
	const highRiskCount = audits.reduce(
		(sum, a) => sum + a.findings.filter((f) => f.risk === "high" || f.risk === "critical").length,
		0,
	);

	return (
		<div className="flex h-full min-h-0">
			<div className="flex w-64 shrink-0 flex-col border-r">
				<div className="border-b p-3">
					<h2 className="text-sm font-semibold">安全审计</h2>
					<div className="mt-2 flex items-center gap-2 text-xs text-muted-foreground">
						<Shield size={14} aria-hidden="true" />
						<span>{totalFindings} 个发现</span>
					</div>
					{highRiskCount > 0 && (
						<div className="mt-1 flex items-center gap-2 text-xs text-red-600">
							<ShieldAlert size={14} aria-hidden="true" />
							<span>{highRiskCount} 个高风险</span>
						</div>
					)}
				</div>
				<div className="flex-1 overflow-y-auto">
					{audits.map(({ tool, findings }) => {
						const maxRisk =
							findings.length === 0
								? "none"
								: findings.reduce((max, f) => {
										const order = ["none", "low", "medium", "high", "critical"];
										return order.indexOf(f.risk) > order.indexOf(max) ? f.risk : max;
									}, "none" as string);

						return (
							<button
								type="button"
								key={tool.id}
								onClick={() => setSelectedToolId(tool.id)}
								className={`flex w-full items-center justify-between border-b px-3 py-2 text-left text-xs transition-colors hover:bg-accent ${
									selectedToolId === tool.id ? "bg-accent" : ""
								}`}
							>
								<span className="truncate">{tool.name}</span>
								<span className={RISK_COLORS[maxRisk as keyof typeof RISK_COLORS]}>
									{RISK_LABELS[maxRisk as keyof typeof RISK_LABELS]}
								</span>
							</button>
						);
					})}
				</div>
			</div>

			<div className="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
				{!selectedAudit ? (
					<div className="flex flex-1 items-center justify-center text-sm text-muted-foreground">
						选择一个工具查看安全审计结果
					</div>
				) : (
					<>
						<div className="flex items-center gap-2">
							<ShieldCheck size={20} className="text-green-600" aria-hidden="true" />
							<h2 className="text-lg font-semibold">{selectedAudit.tool.name}</h2>
						</div>

						{selectedAudit.findings.length === 0 ? (
							<div className="rounded-lg border border-green-200 bg-green-50 p-4 text-sm text-green-700">
								未发现安全问题
							</div>
						) : (
							<div className="flex flex-col gap-2">
								{selectedAudit.findings.map((finding) => (
									<div key={finding.id} className="flex flex-col gap-1 rounded-lg border p-3">
										<div className="flex items-center justify-between">
											<span className="text-sm font-medium">{finding.category}</span>
											<span
												className={`text-xs ${RISK_COLORS[finding.risk as keyof typeof RISK_COLORS]}`}
											>
												{RISK_LABELS[finding.risk as keyof typeof RISK_LABELS]}
											</span>
										</div>
										<p className="text-xs text-muted-foreground">{finding.description}</p>
										<p className="text-xs text-muted-foreground">建议：{finding.recommendation}</p>
									</div>
								))}
							</div>
						)}
					</>
				)}
			</div>
		</div>
	);
}
