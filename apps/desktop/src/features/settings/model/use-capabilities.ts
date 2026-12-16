import { useCallback, useEffect, useRef, useState } from "react";
import {
	type CapabilityEntry,
	capabilityInstall,
	capabilityList,
	capabilitySetEnabled,
	capabilityVerify,
	isTauriHost,
} from "../../../bridge";

const CHECK: Record<string, string> = {
	installed: "安装检查",
	"tools-available": "工具检查",
	"runtime-loadable": "连接检查",
	"live-test": "只读调用",
};

export function message(failure: unknown) {
	const text = failure instanceof Error ? failure.message : String(failure);
	return text.replace(/^([a-z-]+)：/, (prefix, key: string) =>
		CHECK[key] ? `${CHECK[key]}未通过，` : prefix,
	);
}

type Action = "list" | "install" | "verify" | "toggle";
type Work = { action: Action; id: string; enabled?: boolean };
type Operation = { cancel?: () => Promise<void> };
type Result = { id: string; detail: string; failed: boolean };

function step({ action, id }: Work): string {
	if (action === "list") return "读取能力";
	if (action === "verify") return "验证";
	if (action === "toggle") return "切换状态";
	if (id === "context7") return "授权或配置";
	if (id === "ego-lite") return "下载安装";
	return "配置";
}

export function useCapabilities() {
	const [entries, setEntries] = useState<CapabilityEntry[]>([]);
	const [attempted, setAttempted] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState<Work | null>(null);
	const [cancelling, setCancelling] = useState(false);
	const [results, setResults] = useState<Result[]>([]);
	const [changed, setChanged] = useState(false);
	const active = useRef<Operation | null>(null);

	// The host serializes registry changes. Complete one item at a time and
	// keep the same owner through OAuth, configuration, verification and refresh.
	const execute = useCallback(async (tasks: Work[]) => {
		if (active.current || !isTauriHost || !tasks.length) return;
		if (tasks[0]?.action !== "list") setAttempted(true);
		const op: Operation = {};
		active.current = op;
		setResults([]);
		setError(null);
		for (const task of tasks) {
			if (active.current !== op) return;
			const { id, action } = task;
			let current = task;
			setBusy(task);
			let outcome: Result | undefined;
			try {
				let list: CapabilityEntry[];
				switch (action) {
					case "list":
						list = await capabilityList();
						break;
					case "toggle":
						list = await capabilitySetEnabled(id, !!task.enabled);
						break;
					case "verify":
						list = await capabilityVerify(id);
						break;
					case "install": {
						list = await capabilityInstall(id, (cancel) => {
							op.cancel = cancel;
						});
						if (active.current !== op) return;
						op.cancel = undefined;
						setEntries(list);
						const installed = list.find((entry) => entry.id === id);
						if (!installed || installed.state === "not-installed")
							throw new Error("未找到安装结果，请刷新。");
						if (installed.state === "disabled")
							throw new Error("此能力已停用，原设置已保留。请先手动启用。");
						// Current hosts probe before persisting MCP settings. Older
						// hosts still need the explicit verification round trip.
						if (installed.state === "ready") break;
						current = { action: "verify", id };
						setBusy(current);
						list = await capabilityVerify(id);
						break;
					}
				}
				if (active.current !== op) return;
				setEntries(list);
				if (action !== "list") {
					setChanged(true);
					if (action !== "toggle") outcome = { id, detail: "已验证", failed: false };
				}
			} catch (failure) {
				if (active.current !== op) return;
				const reason = message(failure);
				const detail = /^(验证|授权|下载|配置|安装)失败/.test(reason)
					? reason
					: `${step(current)}失败，${reason}`;
				if (action === "list") {
					setEntries([]);
					setError(detail);
				} else {
					outcome = { id, detail, failed: true };
					if (tasks.length === 1) setError(detail);
					try {
						const updated = await capabilityList();
						if (active.current === op) setEntries(updated);
					} catch (refresh) {
						if (active.current === op) {
							setEntries([]);
							setError(`${detail} 刷新失败，${message(refresh)}`);
						}
					}
				}
			}
			if (active.current !== op) return;
			op.cancel = undefined;
			setCancelling(false);
			if (outcome) {
				const completed = outcome;
				setResults((previous) => [...previous, completed]);
			}
		}
		if (active.current === op) {
			active.current = null;
			setBusy(null);
		}
	}, []);

	useEffect(() => {
		void execute([{ action: "list", id: "" }]);
		return () => {
			const op = active.current;
			active.current = null;
			void op?.cancel?.().catch(() => undefined);
		};
	}, [execute]);

	async function cancel() {
		const op = active.current;
		if (!op?.cancel || cancelling) return;
		setCancelling(true);
		try {
			await op.cancel();
		} catch (failure) {
			if (active.current === op) {
				setError(message(failure));
				setCancelling(false);
			}
		}
	}
	const run = (action: Action, id = "", enabled = false) => execute([{ action, id, enabled }]);
	const batch = (selected: CapabilityEntry[]) =>
		execute(
			selected.map(({ id, state }) => ({
				id,
				action: state === "not-installed" ? "install" : "verify",
			})),
		);
	return { entries, error, busy, run, batch, results, changed, cancelling, cancel, attempted };
}
