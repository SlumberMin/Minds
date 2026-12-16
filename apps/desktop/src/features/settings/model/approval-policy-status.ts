import { useEffect, useState } from "react";
import { type PolicyMode, sessionApprovalMode } from "../../../bridge/approval";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { sessionIdle } from "../../conversation/model/session-idle";
import { useApprovalPolicyStore } from "./approval-policy-store";
import { changeMode, usePermissionChange } from "./permission-change";

export const MODE_LABEL = {
	"read-only": "只读",
	"ask-before-write": "修改前询问",
	yolo: "完全访问",
} satisfies Record<PolicyMode, string>;

export const MODE_HINT = {
	"read-only": "可以读取文件，拒绝写入文件的请求。",
	"ask-before-write": "修改文件或执行命令前先问你。",
	yolo: "可直接修改文件和执行命令。",
} satisfies Record<PolicyMode, string>;

type Owner = ReturnType<typeof useConversationStore.getState>["retry"];
interface Receipt {
	attempt: number;
	id: string;
	owner: Owner;
	saved: PolicyMode;
	mode: PolicyMode | null;
	error?: string;
}

export function useApprovalStatus(saved: PolicyMode) {
	const { loaded, hosted, saving, error, ensureLoaded, reload } = useApprovalPolicyStore();
	const id = useConversationStore((s) => s.sessionId);
	const owner = useConversationStore((s) => s.retry);
	const connecting = useConversationStore((s) => s.phase === "opening" || s.phase === "idle");
	const failed = useConversationStore((s) => s.phase === "failed");
	const idle = useConversationStore(sessionIdle);
	const waiting = useConversationStore((s) => s.pendingRequests.length > 0);
	const [receipt, setReceipt] = useState<Receipt | null>(null);
	const [attempt, setAttempt] = useState(0);
	const queued = usePermissionChange((s) => s.owner === owner && s.mode === saved);
	const connected = loaded && hosted && !connecting && !failed && !!id;

	useEffect(() => {
		void ensureLoaded();
	}, [ensureLoaded]);

	useEffect(() => {
		setReceipt(null);
		if (!id || !connected) return;
		let active = true;
		const record = (mode: PolicyMode | null, error?: string) => {
			if (active) setReceipt({ id, owner, saved, mode, error, attempt });
		};
		void sessionApprovalMode(id).then(
			(mode) => record(mode),
			() => record(null, "无法确认当前对话的权限，请重新读取。"),
		);
		return () => {
			active = false;
		};
	}, [id, connected, owner, saved, attempt]);

	const current =
		connected &&
		receipt?.id === id &&
		receipt.owner === owner &&
		receipt.saved === saved &&
		receipt.attempt === attempt
			? receipt
			: null;
	const active = current?.mode ?? null;
	const pending = active !== null && active !== saved;
	const problem = error ?? current?.error;
	const loading = !loaded || (connected && !current);
	const next = MODE_LABEL[saved];

	function status() {
		if (problem)
			return { label: active ? `${MODE_LABEL[active]} · 未保存` : "权限未确认", detail: problem };
		if (!loaded || saving || loading) {
			const text = saving ? "正在保存权限…" : "正在读取权限…";
			return { label: active ? `${MODE_LABEL[active]} · 保存中` : text, detail: text };
		}
		if (!hosted) return { label: "权限预览", detail: "当前为预览，选择不会保存或改变实际权限。" };
		if (!id)
			return { label: `新任务 · ${next}`, detail: `还没有打开对话。新任务将使用「${next}」。` };
		if (connecting) return { label: "正在确认权限…", detail: "连接后会显示当前对话的权限。" };
		if (failed) return { label: "权限未确认", detail: `请重新打开对话。新任务将使用「${next}」。` };
		if (!active) return { label: "权限不适用", detail: "当前对话不支持调整权限。" };
		const name = MODE_LABEL[active];
		if (!pending) return { label: name, detail: `当前对话使用「${name}」。${MODE_HINT[active]}` };
		return {
			label: `当前${name} · 待切换`,
			detail: `当前对话仍为「${name}」。${MODE_HINT[active]}${
				active === "yolo" ? "桌面工具已按新设置检查。" : ""
			}${queued ? (idle ? "正在切换到" : "本轮结束后自动切换到") : "可在本对话切换到"}「${next}」。${active === "yolo" && !idle ? "如需立即停止执行，请先停止本轮。" : ""}`,
		};
	}

	return {
		...status(),
		id,
		active,
		saved,
		pending,
		loading,
		saving,
		problem,
		waiting,
		queued,
		setMode: (mode: PolicyMode) => {
			if (useConversationStore.getState().retry === owner) return changeMode(mode, active);
		},
		retry: () => {
			if (error) void reload();
			else setAttempt((n) => n + 1);
		},
	};
}

export type ApprovalStatus = ReturnType<typeof useApprovalStatus>;
