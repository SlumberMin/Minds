// Thin Promptfoo provider and CLI. The Rust policy owns both routing and assembly.
import { execFileSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const file = fileURLToPath(import.meta.url);

function policy(raw) {
	if (typeof raw !== "string") throw new TypeError("prompt must be a string");
	const stdout = execFileSync(
		"cargo",
		["run", "--locked", "--quiet", "-p", "minds-eval-runner", "--", "--policy", raw],
		{ cwd: dirname(file), encoding: "utf8", windowsHide: true },
	);
	const result = JSON.parse(stdout);
	if (
		typeof result?.kind !== "string" ||
		typeof result.prefix !== "string" ||
		typeof result.prepared !== "string"
	)
		throw new TypeError("invalid policy response");
	return result;
}

export default class MindsPolicy {
	id() {
		return "minds-embedded-policy";
	}

	async callApi(prompt) {
		return { output: JSON.stringify(policy(prompt)) };
	}
}

if (process.argv[1] && resolve(process.argv[1]) === file) {
	process.stdout.write(`${policy(process.argv[2] ?? "").kind}\n`);
}
