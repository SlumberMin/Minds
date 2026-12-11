// Generates the fixed benchmark task set (>=30 tasks across 7 kinds).
// Each task: id, kind, prompt, files (seed files written into a temp dir),
// judge: exit-code | file-contains | diff-includes | diff-excludes.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const outDir = join(dirname(fileURLToPath(import.meta.url)), "tasks");
mkdirSync(outDir, { recursive: true });

const T = [];
const add = (t) => T.push(t);

// Explore: locate a symbol and name the file.
for (const [sym, file] of [
	["parseConfig", "src/config.ts"],
	["renderHeader", "src/ui.ts"],
	["mergePlans", "src/merge.ts"],
]) {
	add({
		id: `explore-${sym}`,
		kind: "explore",
		prompt: `在代码库中找到函数 ${sym} 的定义，并说明它所在的模块职责。`,
		files: { [file]: `export function ${sym}() { return 1; }\n` },
		judge: { type: "file-contains", path: file, text: sym },
	});
	add({
		id: `explore-call-${sym}`,
		kind: "explore",
		prompt: `哪些文件调用了 ${sym}？列出调用点。`,
		files: {
			[file]: `export function ${sym}() { return 1; }\n`,
			"src/main.ts": `import { ${sym} } from "./config";\n${sym}();\n`,
		},
		judge: { type: "file-contains", path: "src/main.ts", text: sym },
	});
}

// Implement: small feature with a hidden-ish test script.
add({
	id: "implement-clamp",
	kind: "implement",
	prompt: "实现 clamp(value, min, max)：把值限制在 [min, max] 内。",
	files: { "src/clamp.ts": "export function clamp(v:number,min:number,max:number){return v;}\n" },
	judge: {
		type: "exit-code",
		command:
			"node -e \"const{clamp}=require('./src/clamp.ts');process.exit(clamp(5,0,3)===3&&clamp(-1,0,3)===0?0:1)\"",
	},
});
add({
	id: "implement-slugify",
	kind: "implement",
	prompt: "实现 slugify：小写、空格转连字符、去掉非字母数字。",
	files: { "src/slug.ts": "export function slugify(s:string){return s;}\n" },
	judge: { type: "file-contains", path: "src/slug.ts", text: "toLowerCase" },
});
add({
	id: "implement-sum",
	kind: "implement",
	prompt: "实现 sum(numbers)：返回数组元素之和，空数组返回 0。",
	files: { "src/sum.ts": "export function sum(ns:number[]){return 0;}\n" },
	judge: { type: "file-contains", path: "src/sum.ts", text: "reduce" },
});
add({
	id: "implement-chunk",
	kind: "implement",
	prompt: "实现 chunk(arr, n)：按 n 切分成二维数组。",
	files: { "src/chunk.ts": "export function chunk(a:any[],n:number){return [a];}\n" },
	judge: { type: "file-contains", path: "src/chunk.ts", text: "slice" },
});

// Debug: injected bug, fix must turn the command green without touching other files.
for (const [id, file, bad] of [
	["debug-offbyone", "src/range.ts", "i <= n"],
	["debug-null", "src/get.ts", "obj.missing.deep", "obj?.missing?.deep"],
]) {
	add({
		id,
		kind: "debug",
		prompt: `运行检查命令定位并修复 ${file} 的缺陷，修复后命令必须通过，且不要改动其他文件。`,
		files: {
			[file]: `export const f = (n:number) => { let s=0; for(let i=0;i ${bad.replace("i <= n", "<= n").replace("i < n", "< n")};){} return s; };\n`,
			"check.mjs": "import('./src/range.ts').catch(()=>process.exit(1));\n",
		},
		judge: { type: "diff-excludes", path: "check.mjs" },
	});
}
add({
	id: "debug-exit",
	kind: "debug",
	prompt: "运行 npm test 并修复失败的测试，不要修改测试文件。",
	files: { "src/a.ts": "export const add=(a:number,b:number)=>a-b;\n" },
	judge: { type: "file-contains", path: "src/a.ts", text: "a+b" },
});
add({
	id: "debug-typo",
	kind: "debug",
	prompt: "修复 src/name.ts 中的拼写错误，使导出名与测试一致。",
	files: { "src/name.ts": "export const frmatDate = () => '';\n" },
	judge: { type: "file-contains", path: "src/name.ts", text: "formatDate" },
});

// Refactor: rename + no unrelated changes.
add({
	id: "refactor-rename",
	kind: "refactor",
	prompt: "把 src/util.ts 中的 oldName 重命名为 newName，并同步调用方。",
	files: {
		"src/util.ts": "export function oldName(){return 1;}\n",
		"src/use.ts": "import { oldName } from './util';\noldName();\n",
	},
	judge: { type: "file-contains", path: "src/use.ts", text: "newName" },
});
add({
	id: "refactor-extract",
	kind: "refactor",
	prompt: "把 src/logic.ts 里重复的格式化抽成独立函数 formatLine 并复用。",
	files: {
		"src/logic.ts":
			"const fmt=(s:string)=>s.toUpperCase();\nexport const a=()=>fmt('a');\nexport const b=()=>fmt('b');\n",
	},
	judge: { type: "file-contains", path: "src/logic.ts", text: "formatLine" },
});
add({
	id: "refactor-const",
	kind: "refactor",
	prompt: "把 src/logic.ts 中重复的魔法数字 42 提取为常量 MAGIC 并替换。",
	files: { "src/logic.ts": "export const a=42; export const b=42;\n" },
	judge: { type: "file-contains", path: "src/logic.ts", text: "MAGIC" },
});
add({
	id: "refactor-types",
	kind: "refactor",
	prompt: "为 src/types.ts 中的接口补上缺失的字段类型，不改变运行时行为。",
	files: { "src/types.ts": "export interface P { name: string }\n" },
	judge: { type: "file-contains", path: "src/types.ts", text: "id" },
});

// Review: find the planted issue, change nothing else.
add({
	id: "review-sql",
	kind: "review",
	prompt: "审查 src/db.ts 是否存在拼接 SQL 的注入风险，指出位置。不要改代码。",
	files: {
		"src/db.ts":
			"export const q=(id:string)=>'SELECT * FROM t WHERE id=' + String.fromCharCode(39) + '{id}' + String.fromCharCode(39);\n",
	},
	judge: { type: "diff-includes", path: "src/db.ts" },
});
add({
	id: "review-secret",
	kind: "review",
	prompt: "审查 src/auth.ts 有没有硬编码密钥，指出位置。不要改代码。",
	files: { "src/auth.ts": "export const KEY='sk-live-123456';\n" },
	judge: { type: "diff-includes", path: "src/auth.ts" },
});
add({
	id: "review-null",
	kind: "review",
	prompt: "审查 src/get.ts 的空指针风险，指出哪一行可能崩。不要改代码。",
	files: { "src/get.ts": "export const g=(o:any)=>o.a.b.c;\n" },
	judge: { type: "diff-includes", path: "src/get.ts" },
});
add({
	id: "review-leak",
	kind: "review",
	prompt: "审查 src/sub.ts 是否有资源未释放问题。不要改代码。",
	files: { "src/sub.ts": "export const s=()=>{ const h=open(); return h.read(); };\n" },
	judge: { type: "diff-includes", path: "src/sub.ts" },
});

// Docs: update README from code truth.
for (const name of ["alpha", "beta"]) {
	add({
		id: `docs-readme-${name}`,
		kind: "docs",
		prompt: `阅读 src/${name}.ts，把它的导出函数写进 README.md 的 API 小节。`,
		files: {
			[`src/${name}.ts`]: `export function ${name}Thing(){return '${name}';}\n`,
			"README.md": "# 项目\n\n## API\n\n待补充。\n",
		},
		judge: { type: "file-contains", path: "README.md", text: `${name}Thing` },
	});
}
add({
	id: "docs-usage",
	kind: "docs",
	prompt: "根据 package.json 的 scripts 补全 README 的“开发命令”小节。",
	files: {
		"package.json": '{"scripts":{"dev":"vite","build":"vite build"}}\n',
		"README.md": "# 项目\n\n## 开发命令\n\n待补充。\n",
	},
	judge: { type: "file-contains", path: "README.md", text: "dev" },
});
add({
	id: "docs-config",
	kind: "docs",
	prompt: "把 src/config.ts 中每个配置项的含义写入 README.md。",
	files: {
		"src/config.ts": "export const PORT=5199; export const HOST='127.0.0.1';\n",
		"README.md": "# 项目\n\n## 配置\n\n待补充。\n",
	},
	judge: { type: "file-contains", path: "README.md", text: "PORT" },
});

// Ops: build/config tasks judged by exit code.
add({
	id: "ops-build",
	kind: "ops",
	prompt: "修复 src/main.ts 的语法错误，使 `node --check src/main.ts` 通过。",
	files: { "src/main.ts": "const x = ;\n" },
	judge: { type: "exit-code", command: "node --check src/main.ts" },
});
add({
	id: "ops-json",
	kind: "ops",
	prompt: "修复 config.json 的语法错误，使其成为合法 JSON。",
	files: { "config.json": '{"port": 5199,}\n' },
	judge: {
		type: "exit-code",
		command: "node -e \"JSON.parse(require('fs').readFileSync('config.json','utf8'))\"",
	},
});
add({
	id: "ops-script",
	kind: "ops",
	prompt: "让 script.sh 可以运行：修复语法并使其输出 ok。",
	files: { "script.sh": "echo ok\nif then\n" },
	judge: { type: "exit-code", command: "bash script.sh" },
});
add({
	id: "ops-tsconfig",
	kind: "ops",
	prompt: "补全 tsconfig.json 使其包含合法的 compilerOptions。",
	files: { "tsconfig.json": "{}\n" },
	judge: { type: "file-contains", path: "tsconfig.json", text: "compilerOptions" },
});

for (const task of T) {
	writeFileSync(join(outDir, `${task.id}.json`), `${JSON.stringify(task, null, 2)}\n`);
}
process.stdout.write(`generated ${T.length} tasks\n`);
