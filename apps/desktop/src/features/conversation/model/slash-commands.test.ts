import type { SlashCommand } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import {
	commandLabel,
	isCompleteCommand,
	isSlashQuery,
	rankSlashCommands,
	slashQuery,
} from "./slash-commands";

function command(name: string, overrides: Partial<SlashCommand> = {}): SlashCommand {
	return {
		name,
		description: null,
		argumentHint: null,
		aliases: [],
		source: "builtin",
		...overrides,
	};
}

const CATALOG: SlashCommand[] = [
	command("model", { description: "Show current model selection", argumentHint: "[model]" }),
	command("moderation", { description: "Review flagged content" }),
	command("compact", { description: "Compact the context" }),
	command("clear", { aliases: ["reset"] }),
];

describe("slash commands", () => {
	it("recognises a slash query only at the start of the first line", () => {
		expect(isSlashQuery("/mod")).toBe(true);
		expect(isSlashQuery("/")).toBe(true);
		// A path or a date is not a command.
		expect(isSlashQuery("see src/app/foo")).toBe(false);
		// Once an argument is being typed, the menu is closed.
		expect(isSlashQuery("/model gpt")).toBe(false);
	});

	it("extracts the name being typed", () => {
		expect(slashQuery("/Mod")).toBe("mod");
		expect(slashQuery("/")).toBe("");
		expect(slashQuery("not a command")).toBe("");
	});

	it("lists everything for an empty query", () => {
		expect(rankSlashCommands(CATALOG, "")).toHaveLength(4);
	});

	// Prefix matches rank above description-only matches. `/flag` matches nothing
	// by name but one command by description, so it exercises the second tier.
	it("ranks prefix matches above description matches", () => {
		const ranked = rankSlashCommands(CATALOG, "compact");
		expect(ranked[0]?.command.name).toBe("compact");
		expect(ranked[0]?.exactPrefix).toBe(true);

		const byDescription = rankSlashCommands(CATALOG, "flagged");
		expect(byDescription.map((match) => match.command.name)).toEqual(["moderation"]);
		expect(byDescription[0]?.exactPrefix).toBe(false);
	});

	it("finds a command by alias", () => {
		const ranked = rankSlashCommands(CATALOG, "res");
		expect(ranked[0]?.command.name).toBe("clear");
		expect(ranked[0]?.exactPrefix).toBe(true);
	});

	it("respects the limit", () => {
		expect(rankSlashCommands(CATALOG, "", 2)).toHaveLength(2);
	});

	// Sending is the runtime's job; this only decides whether to close the menu
	// and let the composer submit.
	it("knows when the draft names a real command", () => {
		expect(isCompleteCommand("/model", CATALOG)).toBe(true);
		expect(isCompleteCommand("/model gpt", CATALOG)).toBe(true);
		expect(isCompleteCommand("/reset", CATALOG)).toBe(true);
		expect(isCompleteCommand("/nope", CATALOG)).toBe(false);
		expect(isCompleteCommand("model", CATALOG)).toBe(false);
	});

	it("shows the argument hint beside the name", () => {
		expect(commandLabel(command("model", { argumentHint: "[model]" }))).toBe("model [model]");
		expect(commandLabel(command("clear"))).toBe("clear");
	});
});
