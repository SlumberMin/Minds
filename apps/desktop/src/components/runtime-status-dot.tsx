import { useEffect } from "react";
import { type EngineVerdict, useEngineStore } from "../features/engine/model/engine-store";

/**
 * Runtime readiness dot in the header (design doc §12.1).
 *
 * It reads the engine store's verdict instead of asking the host itself, so the
 * header cannot call an engine "ready" that the wizard or the session would not.
 *
 * Shape carries the state, not colour: filled when ready, a ring while checking,
 * a square when nothing usable is installed, a half-filled ring in browser
 * preview mode and a hollow square when the engine has no model yet.
 */
const LOOK: Record<EngineVerdict, { label: string; className: string }> = {
	checking: {
		label: "正在检测 AI 引擎",
		className: "inline-block size-2 rounded-full border border-muted-foreground/60",
	},
	preview: {
		label: "浏览器预览：使用内置演示，无需安装",
		className: "inline-block size-2 rounded-full border-2 border-primary",
	},
	missing: {
		label: "未检测到 AI 引擎",
		className: "inline-block size-2 rounded-[2px] bg-muted-foreground/60",
	},
	"version-mismatch": {
		label: "AI 引擎版本不匹配",
		className: "inline-block size-2 rounded-[2px] bg-destructive",
	},
	"no-models": {
		label: "AI 引擎没有可用的模型",
		className: "inline-block size-2 rounded-[2px] border-2 border-primary",
	},
	ready: {
		label: "AI 引擎就绪",
		className: "inline-block size-2 rounded-full bg-primary",
	},
	unavailable: {
		label: "无法读取 AI 引擎状态",
		className: "inline-block size-2 rounded-[2px] border-2 border-destructive",
	},
};

export function RuntimeStatusDot() {
	const verdict = useEngineStore((state) => state.verdict);
	const version = useEngineStore((state) => state.status?.version ?? null);
	const check = useEngineStore((state) => state.check);

	useEffect(() => {
		// Only ask when nobody has yet; later answers arrive through the store.
		if (useEngineStore.getState().revision === 0) void check();
	}, [check]);

	const look = LOOK[verdict];
	const label = verdict === "ready" && version ? `${look.label} v${version}` : look.label;
	return <span role="img" aria-label={label} title={label} className={look.className} />;
}
