import { describe, expect, it, vi } from "vitest";
import { type CommandDefinition, CommandRegistry } from "./command-registry";
import { pinyinKeys, rankCommands, scoreMatch } from "./fuzzy";

const COMMANDS = [
	{ id: "session.new", title: "新建会话", group: "会话" as const, keywords: ["new session"] },
	{ id: "session.list", title: "会话列表", group: "会话" as const, keywords: ["sessions"] },
	{ id: "model.switch", title: "切换模型", group: "模型" as const, keywords: ["model"] },
	{ id: "settings.approval", title: "审批模式", group: "设置" as const, keywords: ["approval"] },
	{ id: "settings.open", title: "打开设置", group: "设置" as const, keywords: ["settings"] },
];

describe("scoreMatch", () => {
	it("returns 0 for an empty query", () => {
		expect(scoreMatch("anything", "")).toBe(0);
	});

	it("rejects a query that is not a subsequence", () => {
		expect(scoreMatch("switch model", "xyz")).toBeNull();
	});

	it("scores a consecutive match higher than a scattered one", () => {
		const consecutive = scoreMatch("new session", "session") ?? Number.NEGATIVE_INFINITY;
		const scattered = scoreMatch("s e s s i o n", "session") ?? Number.NEGATIVE_INFINITY;
		expect(consecutive).toBeGreaterThan(scattered);
	});

	it("rewards a match at a word start", () => {
		const wordStart = scoreMatch("switch model", "model") ?? Number.NEGATIVE_INFINITY;
		const midWord = scoreMatch("switchmodel", "model") ?? Number.NEGATIVE_INFINITY;
		expect(wordStart).toBeGreaterThan(midWord);
	});

	it("rewards a match at the very start of the title", () => {
		const atStart = scoreMatch("new session", "new") ?? Number.NEGATIVE_INFINITY;
		const later = scoreMatch("a new session", "new") ?? Number.NEGATIVE_INFINITY;
		expect(atStart).toBeGreaterThan(later);
	});
});

describe("pinyinKeys", () => {
	it("produces initials and full syllables", () => {
		const [initials, full] = pinyinKeys("新建会话");
		expect(initials).toBe("xjhh");
		expect(full).toBe("xinjianhuihua");
	});

	it("leaves unmapped characters as themselves", () => {
		const [initials] = pinyinKeys("A区");
		expect(initials).toBe("Aq");
	});
});

describe("rankCommands", () => {
	it("returns everything in registry order for an empty query", () => {
		const ranked = rankCommands(COMMANDS, "");
		expect(ranked.map((command) => command.id)).toEqual(COMMANDS.map((command) => command.id));
	});

	it("finds a command by its title", () => {
		const ranked = rankCommands(COMMANDS, "模型");
		expect(ranked[0]?.id).toBe("model.switch");
	});

	it("finds a command by pinyin initials", () => {
		// The whole point of the pinyin keys: xjhh → 新建会话.
		const ranked = rankCommands(COMMANDS, "xjhh");
		expect(ranked[0]?.id).toBe("session.new");
	});

	it("finds a command by full pinyin", () => {
		const ranked = rankCommands(COMMANDS, "xinjian");
		expect(ranked[0]?.id).toBe("session.new");
	});

	it("finds a command by an English keyword", () => {
		const ranked = rankCommands(COMMANDS, "approval");
		expect(ranked[0]?.id).toBe("settings.approval");
	});

	it("excludes non-matches", () => {
		const ranked = rankCommands(COMMANDS, "zzzz");
		expect(ranked).toHaveLength(0);
	});

	it("is deterministic for equal scores", () => {
		const a = rankCommands(COMMANDS, "s");
		const b = rankCommands(COMMANDS, "s");
		expect(a.map((command) => command.id)).toEqual(b.map((command) => command.id));
	});

	it("prefers the shorter title when scores tie", () => {
		const ranked = rankCommands(
			[
				{ id: "b", title: "打开设置面板", group: "设置" },
				{ id: "a", title: "打开设置", group: "设置" },
			],
			"打开设置",
		);
		expect(ranked[0]?.id).toBe("a");
	});

	it("carries the shortcut through for display", () => {
		const ranked = rankCommands(
			[{ id: "x", title: "测试", group: "帮助", shortcut: "Ctrl K" }],
			"测试",
		);
		expect(ranked[0]?.shortcut).toBe("Ctrl K");
	});

	it("puts recent commands first when nothing is typed", () => {
		const ranked = rankCommands(COMMANDS, "", ["settings.open", "model.switch"]);
		expect(ranked.slice(0, 2).map((command) => command.id)).toEqual([
			"settings.open",
			"model.switch",
		]);
	});

	it("leaves live entries out of an empty query", () => {
		const live = {
			id: "session.open.1",
			title: "旧对话",
			group: "会话" as const,
			searchOnly: true,
		};
		expect(rankCommands([...COMMANDS, live], "").map((command) => command.id)).not.toContain(
			live.id,
		);
		// Unless the user just used it: a recent entry is exactly what the empty
		// list exists to show.
		expect(rankCommands([...COMMANDS, live], "", [live.id])[0]?.id).toBe(live.id);
	});

	it("finds a live entry once something is typed", () => {
		const live = {
			id: "session.open.1",
			title: "旧对话",
			group: "会话" as const,
			searchOnly: true,
		};
		expect(rankCommands([...COMMANDS, live], "旧对话").map((command) => command.id)).toContain(
			live.id,
		);
	});

	it("carries the reason a command cannot run", () => {
		const ranked = rankCommands(
			[
				{
					id: "conversation.abort",
					title: "中止当前回答",
					group: "会话",
					disabledReason: () => "当前没有正在运行的回答",
				},
			],
			"中止",
		);
		expect(ranked[0]?.disabled).toBe("当前没有正在运行的回答");
	});
});

describe("CommandRegistry", () => {
	function command(id: string, run: () => void | Promise<void>): CommandDefinition {
		return { id, title: id, group: "帮助", run };
	}

	it("registers and runs a command", async () => {
		const registry = new CommandRegistry();
		const run = vi.fn();
		registry.register(command("a.b", run));
		expect(await registry.run("a.b")).toBe(true);
		expect(run).toHaveBeenCalledOnce();
	});

	it("ignores an unknown id", async () => {
		const registry = new CommandRegistry();
		expect(await registry.run("nope")).toBe(false);
	});

	it("does not run a command that says why it cannot", async () => {
		const registry = new CommandRegistry();
		const run = vi.fn();
		registry.register({ ...command("a.b", run), disabledReason: () => "先打开一个对话" });
		expect(await registry.run("a.b")).toBe(false);
		expect(run).not.toHaveBeenCalled();
	});

	it("takes commands from a source, and drops them when it is removed", () => {
		const registry = new CommandRegistry();
		registry.register(command("a.b", vi.fn()));
		const remove = registry.addSource(() => [command("live.c", vi.fn())]);
		expect(registry.size()).toBe(2);
		expect(registry.get("live.c")?.title).toBe("live.c");
		remove();
		expect(registry.size()).toBe(1);
		expect(registry.get("live.c")).toBeUndefined();
	});

	it("lets a source replace a static command", async () => {
		const registry = new CommandRegistry();
		const staticRun = vi.fn();
		const liveRun = vi.fn();
		registry.register(command("a.b", staticRun));
		registry.addSource(() => [{ ...command("a.b", liveRun), title: "上下文版本" }]);
		expect(registry.get("a.b")?.title).toBe("上下文版本");
		await registry.run("a.b");
		expect(liveRun).toHaveBeenCalledOnce();
		expect(staticRun).not.toHaveBeenCalled();
	});

	it("lets a later registration replace an earlier one", () => {
		const registry = new CommandRegistry();
		const first = vi.fn();
		const second = vi.fn();
		registry.register(command("a.b", first));
		registry.register({ ...command("a.b", second), title: "replaced" });
		expect(registry.size()).toBe(1);
		expect(registry.get("a.b")?.title).toBe("replaced");
	});

	it("awaits an async command before reporting success", async () => {
		const registry = new CommandRegistry();
		let finished = false;
		registry.register(
			command("a.b", async () => {
				await Promise.resolve();
				finished = true;
			}),
		);
		await registry.run("a.b");
		expect(finished).toBe(true);
	});
});
