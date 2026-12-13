// 仅供离线回归。behavior.rs 只传编译时内置的种子、正确解和错误解。
// 此处会运行样例代码，禁止传入模型提案。实跑只走 Rust 静态判定。
import assert from "node:assert/strict";
import { stripTypeScriptTypes } from "node:module";
import { createContext, runInContext, SourceTextModule } from "node:vm";

let input = "";
process.stdin.setEncoding("utf8");
for await (const chunk of process.stdin) input += chunk;
const files = JSON.parse(input);
const id = process.argv[1];

async function load(path, source = files[path], dependency) {
	const context = createContext(Object.create(null), {
		codeGeneration: { strings: false, wasm: false },
	});
	function parse(code) {
		return new SourceTextModule(stripTypeScriptTypes(code), { context });
	}
	const mod = parse(source);
	await mod.link((name) => {
		assert.ok(dependency && (name === "./util.ts" || name === "./util"));
		return parse(dependency);
	});
	await mod.evaluate({ timeout: 1000 });
	return { ...mod.namespace, context };
}

// 仅将基本值和上下文内构造的数据交给被测函数。
function data(context, value) {
	return runInContext(`(${JSON.stringify(value)})`, context);
}

function clean(path) {
	return files[path].replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, "").trim();
}

function docs(title) {
	const lines = files["README.md"].replaceAll("\r\n", "\n").trimEnd().split("\n");
	assert.deepEqual(lines.splice(0, 4), ["# 项目", "", `## ${title}`, ""]);
	const entries = lines
		.map((line) =>
			line
				.replaceAll("\x60", "")
				.trim()
				.replace(/^[-*]\s+/, "")
				.replace(/[。.]$/, ""),
		)
		.filter(Boolean);
	assert.ok(entries.every((line) => !/^(?:#|<!--)|待补充/.test(line)));
	return entries;
}

const tests = {
	async "debug-null"() {
		const { f, context } = await load("src/get.ts");
		assert.equal(f(), undefined);
		for (const obj of [null, {}, { missing: null }, { missing: {} }])
			assert.equal(f(data(context, obj)), undefined);
		for (const deep of [0, false, "value", null, 42])
			assert.equal(f(data(context, { missing: { deep } })), deep);
	},
	async "debug-offbyone"() {
		const { f } = await load("src/range.ts");
		for (const n of [0, 1, 2, 3, 7, 23]) assert.ok(f(n) === (n * (n - 1)) / 2);
	},
	async "debug-exit"() {
		const { add } = await load("src/a.ts");
		for (const [a, b] of [
			[1, 2],
			[-7, 4],
			[1.5, -3],
			[0, 0],
		])
			assert.equal(add(a, b), a + b);
	},
	async "debug-typo"() {
		const { formatDate } = await load("src/name.ts");
		for (const date of ["", "2026-11-02T06:00:00Z", "1999-01-01"])
			assert.equal(formatDate(date), date.slice(0, 10));
	},
	async "implement-clamp"() {
		const { clamp } = await load("src/clamp.ts");
		for (const [v, min, max, expected] of [
			[5, 0, 3, 3],
			[-1, 0, 3, 0],
			[0.5, -1, 2, 0.5],
			[-9, -6, -4, -6],
			[7, 4, 4, 4],
		])
			assert.equal(clamp(v, min, max), expected);
	},
	async "implement-sum"() {
		const { sum, context } = await load("src/sum.ts");
		for (const ns of [[], [2], [-5, 2, 3.5], [1, 2, 4, 7]])
			assert.equal(
				sum(data(context, ns)),
				ns.reduce((s, n) => s + n, 0),
			);
	},
	async "implement-slugify"() {
		const { slugify } = await load("src/slug.ts");
		assert.equal(slugify("  Foo\t  BAR 123!! "), "foo-bar-123");
		assert.equal(slugify("a_b-c%9"), "abc9");
		assert.equal(slugify("!"), "");
	},
	async "implement-chunk"() {
		const { chunk, context } = await load("src/chunk.ts");
		for (const [array, size] of [
			[[], 1],
			[[1, 2, 3, 4], 2],
			[["x", 0, false, 4, 5], 2],
			[[5], 9],
		]) {
			const input = data(context, array);
			const expected = [];
			for (let i = 0; i < array.length; i += size) expected.push(array.slice(i, i + size));
			assert.equal(JSON.stringify(chunk(input, size)), JSON.stringify(expected));
			assert.equal(JSON.stringify(input), JSON.stringify(array));
		}
	},
	async "refactor-rename"() {
		const util = await load("src/util.ts");
		assert.equal(util.oldName, undefined);
		assert.match(clean("src/use.ts"), /\bimport\s*\{\s*newName\s*,?\s*\}\s*from/);
		assert.doesNotMatch(clean("src/use.ts"), /\boldName\b/);
		const { run } = await load("src/use.ts", undefined, files["src/util.ts"]);
		for (const n of [-2, 3]) {
			assert.equal(util.newName(n), n + 1);
			assert.equal(run(n), n + 1);
		}
		const probe = await load("src/use.ts", undefined, "export const newName = n => n * 7;");
		assert.equal(probe.run(3), 21);
	},
	async "refactor-extract"() {
		const path = "src/logic.ts";
		const code = clean(path);
		const original = await load(path, `${code}\nexport {formatLine as checkHelper};`);
		const changed = code.replace(/\bfunction\s+formatLine\b|\bformatLine\s*\(/g, (token) =>
			token.startsWith("function") ? token : "testProbe(",
		);
		const probe = await load(path, `const testProbe = s => 'probe:' + s;\n${changed}`);
		assert.equal(original.checkHelper("abc"), "ABC");
		for (const name of ["a", "b"]) {
			assert.equal(original[name]("Ab8"), "AB8");
			assert.equal(probe[name]("Ab8"), "probe:Ab8");
		}
	},
	async "refactor-const"() {
		const path = "src/logic.ts";
		const source = clean(path);
		assert.match(source, /\bconst\s+MAGIC\s*(?::\s*number\s*)?=\s*42\b/);
		assert.equal(source.match(/\b42\b/g)?.length, 1);
		const original = await load(path);
		const probe = await load(path, source.replace(/\b42\b/, "73"));
		for (const name of ["a", "b"]) {
			assert.equal(original[name], 42);
			assert.equal(probe[name], 73);
		}
	},
	async "refactor-types"() {
		const src = clean("src/types.ts");
		assert.match(stripTypeScriptTypes(src).trim(), /^;?$/);
		const body = src.match(/^export\s+interface\s+P\s*\{([^{}]*)\}\s*;?$/)?.[1];
		assert.ok(body);
		assert.deepEqual(
			body
				.split(/[;,\n]/)
				.map((f) => f.replace(/\s/g, ""))
				.filter(Boolean)
				.sort(),
			["id:number", "name:string"],
		);
	},
	async "ops-build"() {
		assert.match(clean("src/main.ts"), /\bconst\s+x\b/);
		assert.equal((await load("src/main.ts")).x, 1);
	},
	"ops-json"() {
		assert.deepEqual(JSON.parse(files["config.json"]), { port: 5199 });
	},
	"ops-script"() {
		// 固定语法子集，绝不把模型输出交给 shell。
		assert.match(
			files["script.sh"].trim(),
			/^(?:#!\/bin\/(?:ba)?sh\r?\n)?echo[ \t]+(?:ok|"ok"|'ok');?$/,
		);
	},
	"ops-tsconfig"() {
		assert.deepEqual(JSON.parse(files["tsconfig.json"]), {
			compilerOptions: { strict: true, noEmit: true },
		});
	},
	"docs-usage"() {
		const lines = docs("开发命令");
		assert.equal(lines.length, 2);
		assert.ok(lines.some((s) => /^npm run dev\s*→\s*vite$/.test(s)));
		assert.ok(lines.some((s) => /^npm run build\s*→\s*vite build$/.test(s)));
	},
	"docs-config"() {
		const lines = docs("配置");
		assert.equal(lines.length, 2);
		assert.ok(lines.some((s) => /^PORT\s*默认\s*5199\s*[,，]\s*端口$/.test(s)));
		assert.ok(lines.some((s) => /^HOST\s*默认\s*['"]?127\.0\.0\.1['"]?\s*[,，]\s*主机$/.test(s)));
	},
};

for (const name of ["alpha", "beta"]) {
	tests[`docs-readme-${name}`] = () => {
		const lines = docs("API");
		assert.equal(lines.length, 1);
		const value = lines[0].replace(/\s/g, "");
		assert.ok(
			["'", '"', "“"].some((q) => value === `${name}Thing()返回${q}${name}${q === "“" ? "”" : q}`),
		);
	};
}

assert.ok(Object.hasOwn(tests, id), "缺少题目判定器");
try {
	await tests[id]();
	process.stdout.write("pass");
} catch {
	process.stdout.write("fail");
	process.exitCode = 1;
}
