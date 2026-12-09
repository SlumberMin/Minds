import { Button, IconButton } from "@minds/ui";
import { ChevronDown, ChevronUp, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { PathAction, PathDecision, PathRule } from "../../../bridge";
import { useApprovalPolicyStore } from "../model/approval-policy-store";
import { ACTION_LABEL, DECISION_LABEL } from "../model/path-rules";

const ACTIONS: readonly PathAction[] = ["read", "write", "delete"];
const DECISIONS: readonly PathDecision[] = ["allow", "ask", "deny"];

/**
 * The path rule table (migration plan 4.8).
 *
 * Order is the whole point of the table, so the rows are the rules themselves
 * rather than a sorted view of them: moving a rule up is how a user says "this
 * one wins over the preset below it".
 */
export function PathRulesSection() {
	const rules = useApprovalPolicyStore((state) => state.policy.rules.rules);
	const customized = useApprovalPolicyStore((state) => state.policy.rules.customized);
	const hosted = useApprovalPolicyStore((state) => state.hosted);
	const error = useApprovalPolicyStore((state) => state.error);
	const setDecision = useApprovalPolicyStore((state) => state.setDecision);
	const move = useApprovalPolicyStore((state) => state.move);
	const remove = useApprovalPolicyStore((state) => state.remove);
	const add = useApprovalPolicyStore((state) => state.add);
	const resetPresets = useApprovalPolicyStore((state) => state.resetPresets);
	const ensureLoaded = useApprovalPolicyStore((state) => state.ensureLoaded);
	const [draft, setDraft] = useState("");

	useEffect(() => {
		void ensureLoaded();
	}, [ensureLoaded]);

	return (
		<section className="border-b border-border px-4 py-4">
			<div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					路径规则
				</h2>
				<span className="text-2xs text-muted-foreground">{rules.length} 条</span>
			</div>
			<p className="mt-1 max-w-2xl text-2xs leading-relaxed text-muted-foreground">
				从上到下匹配，第一条命中的规则决定结果；目录规则覆盖它下面的一切。没有规则命中时，读允许、写询问、删询问。
			</p>
			<p className="mt-1 max-w-2xl text-2xs leading-relaxed text-muted-foreground">
				这张表由宿主保管：审批卡片上的标注和它对答复的复核用的是同一份规则。
			</p>
			{!hosted && (
				<p role="note" className="mt-1 max-w-2xl text-2xs text-muted-foreground">
					当前没有可写的宿主，这里的改动只在本次运行内有效。
				</p>
			)}

			{error && (
				<p role="alert" className="mt-1.5 text-2xs text-destructive">
					{error}
				</p>
			)}

			{rules.length === 0 ? (
				<p className="mt-3 text-2xs text-muted-foreground">
					这张表现在是空的：所有路径都按兜底规则处理。恢复预置可以把它们找回来。
				</p>
			) : (
				<ul className="mt-3 divide-y divide-border/60" aria-label="路径规则">
					{rules.map((rule, index) => (
						<RuleRow
							key={rule.id}
							rule={rule}
							first={index === 0}
							last={index === rules.length - 1}
							onDecision={(action, decision) => setDecision(rule.id, action, decision)}
							onMove={(delta) => move(rule.id, delta)}
							onRemove={() => remove(rule.id)}
						/>
					))}
				</ul>
			)}

			<form
				className="mt-3 flex flex-wrap items-center gap-2"
				onSubmit={(event) => {
					event.preventDefault();
					add(draft);
					setDraft("");
				}}
			>
				<input
					value={draft}
					aria-label="新规则的路径"
					placeholder="~/.config/app/（以 / 结尾表示目录）"
					className="h-7 w-64 rounded-md border border-border bg-transparent px-2 font-mono text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
					onChange={(event) => setDraft(event.target.value)}
				/>
				<Button type="submit" size="sm" disabled={draft.trim().length === 0}>
					添加规则
				</Button>
				<Button
					variant="ghost"
					size="sm"
					disabled={!customized || !hosted}
					title={!hosted ? "没有宿主可写" : customized ? undefined : "预置规则没有被改过"}
					onClick={() => void resetPresets()}
				>
					恢复预置
				</Button>
				<span className="text-2xs text-muted-foreground">新规则默认三项都询问。</span>
			</form>
		</section>
	);
}

function RuleRow({
	rule,
	first,
	last,
	onDecision,
	onMove,
	onRemove,
}: {
	rule: PathRule;
	first: boolean;
	last: boolean;
	onDecision: (action: PathAction, decision: PathDecision) => void;
	onMove: (delta: -1 | 1) => void;
	onRemove: () => void;
}) {
	return (
		<li className="flex items-center gap-2 py-1">
			<IconButton label={`上移 ${rule.path}`} size="sm" disabled={first} onClick={() => onMove(-1)}>
				<ChevronUp size={13} strokeWidth={1.5} />
			</IconButton>
			<IconButton label={`下移 ${rule.path}`} size="sm" disabled={last} onClick={() => onMove(1)}>
				<ChevronDown size={13} strokeWidth={1.5} />
			</IconButton>

			<span className="min-w-0 flex-1 truncate font-mono text-2xs" title={rule.path}>
				{rule.path}
			</span>
			<span className="shrink-0 text-2xs text-muted-foreground">
				{rule.source === "preset" ? "预置" : "自定义"}
			</span>

			{ACTIONS.map((action) => (
				<select
					key={action}
					aria-label={`${rule.path} 的${ACTION_LABEL[action]}权限`}
					value={rule[action]}
					className="h-6 w-16 shrink-0 rounded-md border border-border bg-transparent px-1 text-2xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
					onChange={(event) => {
						const decision = DECISIONS.find((candidate) => candidate === event.target.value);
						if (decision) onDecision(action, decision);
					}}
				>
					{DECISIONS.map((decision) => (
						<option key={decision} value={decision}>
							{DECISION_LABEL[decision]}
						</option>
					))}
				</select>
			))}

			<IconButton label={`删除 ${rule.path}`} size="sm" onClick={onRemove}>
				<X size={13} strokeWidth={1.5} />
			</IconButton>
		</li>
	);
}
