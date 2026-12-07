import { useEffect, useState } from "react";
import type { RuntimeInfoDto } from "../bridge";

type Check =
	| { state: "loading" }
	| { state: "preview" }
	| { state: "found"; info: RuntimeInfoDto }
	| { state: "missing" };

/**
 * Runtime readiness dot in the header (design doc §12.1).
 *
 * Shape carries the state, not colour: filled when a runtime is found, a ring
 * while checking, a square when none is installed, a half-filled ring in browser
 * preview mode (the synthetic runtime needs no install).
 */
export function RuntimeStatusDot() {
	const [check, setCheck] = useState<Check>({ state: "loading" });

	useEffect(() => {
		let cancelled = false;
		void (async () => {
			const { detectRuntime, isTauriHost } = await import("../bridge");
			if (!isTauriHost) {
				if (!cancelled) setCheck({ state: "preview" });
				return;
			}
			try {
				const info = await detectRuntime();
				if (!cancelled) {
					setCheck(info.available ? { state: "found", info } : { state: "missing" });
				}
			} catch {
				if (!cancelled) setCheck({ state: "missing" });
			}
		})();
		return () => {
			cancelled = true;
		};
	}, []);

	if (check.state === "found") {
		const version = check.info.version ? ` v${check.info.version}` : "";
		return (
			<span
				role="img"
				aria-label={`Runtime 就绪${version}`}
				title={`Runtime 就绪${version}`}
				className="inline-block size-2 rounded-full bg-primary"
			/>
		);
	}
	if (check.state === "preview") {
		return (
			<span
				role="img"
				aria-label="浏览器预览：使用合成 Runtime"
				title="浏览器预览：使用合成 Runtime，无需安装"
				className="inline-block size-2 rounded-full border-2 border-primary"
			/>
		);
	}
	if (check.state === "missing") {
		return (
			<span
				role="img"
				aria-label="未检测到 Runtime"
				title="未检测到 Runtime"
				className="inline-block size-2 rounded-[2px] bg-muted-foreground/60"
			/>
		);
	}
	return (
		<span
			role="img"
			aria-label="正在检测 Runtime"
			title="正在检测 Runtime"
			className="inline-block size-2 rounded-full border border-muted-foreground/60"
		/>
	);
}
