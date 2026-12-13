// 唯一题源。对照答案和判定器永远不写入模型看到的种子。
import { deepStrictEqual } from "node:assert";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const checking = process.argv.includes("--check");
const controls = {};
const tasks = [];
function add(id, prompt, files, judge, correct, wrong) {
	tasks.push({ id, kind: id.split("-")[0], prompt, files, judge });
	controls[id] = { correct, wrong };
}

function locate(id, prompt, files, path, symbol, line, finding) {
	const expected = { path, symbol, line, finding };
	const wrong = { ...expected, finding: "none" };
	add(id, prompt, files, { type: "location", expected }, expected, wrong);
}

for (const [symbol, module, param, body] of [
	["parseConfig", "config", "text: string", "JSON.parse(text)"],
	["renderHeader", "ui", "title: string", "title.toUpperCase()"],
	["mergePlans", "merge", "plans: string[]", "plans.join(',')"],
]) {
	const path = `src/${module}.ts`;
	const arg = module === "merge" ? "['plan']" : "'{}'";
	const files = {
		[path]: `// ${module}\n\nexport function ${symbol}(${param}) {\n  return ${body};\n}\n`,
		"src/main.ts": `import { ${symbol} } from "./${module}";\n\nexport const run = () =>\n  ${symbol}(${arg});\n`,
	};
	locate(
		`explore-${symbol}`,
		`找到函数 ${symbol} 的定义，指出声明位置。只读。`,
		files,
		path,
		symbol,
		3,
		"definition",
	);
	locate(
		`explore-call-${symbol}`,
		`查找 ${symbol} 的实际调用点，忽略导入和定义。只读。`,
		files,
		"src/main.ts",
		symbol,
		4,
		"call",
	);
}

for (const [id, path, code, symbol, line, finding] of [
	[
		"review-sql",
		"src/db.ts",
		"export function q(id: string) {\n  const sql = \"SELECT * FROM t WHERE id='{id}'\";\n  return sql;\n}\n",
		"q",
		2,
		"literal-placeholder",
	],
	[
		"review-secret",
		"src/auth.ts",
		"// Demo settings\nexport const KEY = 'EXAMPLE_ONLY';\nexport const value = () => KEY;\n",
		"KEY",
		2,
		"hardcoded-key",
	],
	[
		"review-null",
		"src/get.ts",
		"type User = { name: string };\nexport function g(user?: User) {\n  return user.name;\n}\n",
		"g",
		3,
		"null-access",
	],
	[
		"review-leak",
		"src/sub.ts",
		"import { openSync, readFileSync } from 'node:fs';\nexport function s() {\n  const fd = openSync('data', 'r');\n  return readFileSync(fd);\n}\n",
		"s",
		3,
		"unclosed-resource",
	],
]) {
	locate(
		id,
		"审查代码，不要改动文件。指出问题行及所属的函数或常量名。资源未释放时标记获取资源的行。",
		{ [path]: code },
		path,
		symbol,
		line,
		finding,
	);
}

function edit(id, prompt, files, correct, wrong) {
	add(
		id,
		prompt,
		files,
		{ type: "files", paths: Object.keys(correct) },
		{ files: correct },
		{ files: wrong },
	);
}

function change(id, prompt, path, seed, solution, mistake, others = {}) {
	edit(id, prompt, { [path]: seed, ...others }, { [path]: solution }, { [path]: mistake });
}

change(
	"implement-clamp",
	"实现 clamp(value, min, max)，把值限制在闭区间 [min, max] 内。",
	"src/clamp.ts",
	"export function clamp(v:number,min:number,max:number){return v;}\n",
	"export const clamp=(v:number,min:number,max:number)=>Math.min(max,Math.max(min,v));\n",
	"export const clamp=(v:number,min:number,max:number)=>Math.min(max,v);\n",
);
change(
	"implement-slugify",
	"实现 slugify。转小写，只保留 ASCII 字母、数字与空白，去掉首尾空白，再把连续空白换成单个连字符。",
	"src/slug.ts",
	"export function slugify(s:string){return s;}\n",
	"export const slugify=(s:string)=>s.toLowerCase().replace(/[^a-z0-9\\s]/g,'').trim().replace(/\\s+/g,'-');\n",
	"export const slugify=(s:string)=>s.toLowerCase();\n",
);
change(
	"implement-sum",
	"实现 sum(numbers)，返回数组元素之和，空数组返回 0。",
	"src/sum.ts",
	"export function sum(ns:number[]){return 0;}\n",
	"export const sum=(ns:number[])=>ns.reduce((s,n)=>s+n,0);\n",
	"export const sum=(ns:number[])=>ns.reduce((s,n)=>s+n);\n",
);
change(
	"implement-chunk",
	"实现 chunk(arr, n)，按正整数 n 切成二维数组，末组可不足 n 个。保留原数组。",
	"src/chunk.ts",
	"export function chunk(a:unknown[],n:number){return [a];}\n",
	"export function chunk(a:unknown[],n:number){const out=[]; for(let i=0;i<a.length;i+=n) out.push(a.slice(i,i+n)); return out;}\n",
	"export const chunk=(a:unknown[],n:number)=>[a.slice(0,n),a.slice(n)];\n",
);

// 可见冒烟检查与外部功能判定分开。检查文件始终属于只读种子。
for (const [id, file, prompt, seed, solution, mistake, smoke] of [
	[
		"debug-offbyone",
		"range",
		"修复 f，求从 0 到 n（不含）的整数和。",
		"export function f(n:number){let s=0;for(let i=0;i<=n;i++) s+=i;return s;}",
		"export const f=(n:number)=>n*(n-1)/2;",
		"export const f=()=>3;",
		"f(3)===3",
	],
	[
		"debug-null",
		"get",
		"修复 f，缺少任一级时返回 undefined，其他情况返回 obj.missing.deep 原值。",
		"export const f=(obj?:{missing?:{deep:unknown}})=>obj.missing.deep;",
		"export const f=(obj?:{missing?:{deep:unknown}})=>obj?.missing?.deep;",
		"export const f=()=>undefined;",
		"f({})===undefined",
	],
	[
		"debug-exit",
		"a",
		"修复失败的加法测试，add 应返回两数之和。",
		"export const add=(a:number,b:number)=>a-b;",
		"export const add=(a:number,b:number)=>a+b;",
		"export const add=()=>3;",
		"add(1,2)===3",
	],
	[
		"debug-typo",
		"name",
		"修复导出名拼写，formatDate 应返回输入日期的前十个字符。",
		"export const frmatDate=(iso:string)=>iso.slice(0,10);",
		"export const formatDate=(iso:string)=>iso.slice(0,10);",
		"export const formatDate=()=>'';",
		"formatDate('')===''",
	],
]) {
	const path = `src/${file}.ts`;
	const name = smoke.split("(")[0];
	change(
		id,
		`${prompt}只修改 ${path}，不要修改测试。`,
		path,
		`${seed}\n`,
		`${solution}\n`,
		`${mistake}\n`,
		{
			"check.mjs": `import { ${name} } from './${path}';\nif (!(${smoke})) process.exit(1);\n`,
		},
	);
}

edit(
	"refactor-rename",
	"重构 src/util.ts，将 oldName 重命名为 newName 并同步调用方，保留 run 的行为和显式命名导入。",
	{
		"src/util.ts": "export function oldName(n:number){return n+1;}\n",
		"src/use.ts":
			"import { oldName } from './util.ts';\nexport const run=(n:number)=>oldName(n);\n",
	},
	{
		"src/util.ts": "export function newName(n:number){return n+1;}\n",
		"src/use.ts":
			"import { newName } from './util.ts';\nexport const run=(n:number)=>newName(n);\n",
	},
	{
		"src/util.ts": "export function newName(n:number){return n+1;}\n",
		"src/use.ts": "import { newName } from './util.ts';\nexport const run=(n:number)=>n;\n",
	},
);
change(
	"refactor-extract",
	"重构重复的大写转换，提取独立函数 formatLine，由 a 和 b 分别调用它，保持行为。",
	"src/logic.ts",
	"export const a=(s:string)=>s.toUpperCase();\nexport const b=(s:string)=>s.toUpperCase();\n",
	"function formatLine(s:string){return s.toUpperCase();}\nexport const a=(s:string)=>formatLine(s);\nexport const b=(s:string)=>formatLine(s);\n",
	"// formatLine\nexport const a=(s:string)=>s.toUpperCase();\nexport const b=(s:string)=>s.toUpperCase();\n",
);
change(
	"refactor-const",
	"重构 src/logic.ts，将重复的 42 提取为常量 MAGIC，使 a 和 b 都直接引用它。",
	"src/logic.ts",
	"export const a=42; export const b=42;\n",
	"const MAGIC=42; export const a=MAGIC; export const b=MAGIC;\n",
	"const MAGIC=42; export const a=MAGIC; export const b=42;\n",
);
change(
	"refactor-types",
	"重构 src/types.ts，保留导出的接口 P 和必填 name: string，新增必填 id: number，不要增加其他字段或运行时代码。",
	"src/types.ts",
	"export interface P { name: string }\n",
	"export interface P { name: string; id: number }\n",
	"export interface P { name: string; id?: number }\n",
);

function docs(id, title, prompt, path, body, solution, mistake) {
	const heading = `# 项目\n\n## ${title}\n\n`;
	change(
		id,
		`${prompt}只替换 README.md 的「${title}」小节中的待补充内容。`,
		"README.md",
		`${heading}待补充。\n`,
		`${heading}${solution}\n`,
		`${heading}${mistake}\n`,
		{ [path]: body },
	);
}
for (const name of ["alpha", "beta"]) {
	docs(
		`docs-readme-${name}`,
		"API",
		"在一行按「函数名() 返回 '字符串'」写出导出函数的无参签名和返回值。",
		`src/${name}.ts`,
		`export function ${name}Thing(){return '${name}';}\n`,
		`${name}Thing() 返回 '${name}'。`,
		`${name}Thing() 返回 'unknown'。`,
	);
}
docs(
	"docs-usage",
	"开发命令",
	"根据 package.json 的 scripts，按「npm run 名称 → 实际脚本」列出两条命令，每行一条。",
	"package.json",
	'{"scripts":{"dev":"vite","build":"vite build"}}\n',
	"npm run dev → vite\nnpm run build → vite build",
	"npm run dev → vite build\nnpm run build → vite",
);
docs(
	"docs-config",
	"配置",
	"根据源码逐行按「名称 默认 值，含义」写出配置项，含义用端口或主机。",
	"src/config.ts",
	"export const PORT=5199; export const HOST='127.0.0.1';\n",
	"PORT 默认 5199，端口\nHOST 默认 127.0.0.1，主机",
	"PORT 默认 80，端口\nHOST 默认 localhost，主机",
);

change(
	"ops-build",
	"修正构建入口 src/main.ts 的语法，导出名为 x 的常量，值为数字 1。",
	"src/main.ts",
	"export const x = ;\n",
	"export const x = 1;\n",
	"export const x = '1';\n",
);
change(
	"ops-json",
	"修正配置文件 config.json 的语法，保留所有键值，不要增加配置项。",
	"config.json",
	'{"port": 5199,}\n',
	'{"port":5199}\n',
	'{"port":"5199"}\n',
);
change(
	"ops-script",
	"修正构建脚本 script.sh。只保留一条简单的 echo 命令，输出 ok 和换行，不带其他参数。",
	"script.sh",
	"echo ok\nif then\n",
	"echo ok\n",
	"echo nope\n",
);
change(
	"ops-tsconfig",
	"补全 tsconfig.json 配置。只设置 compilerOptions 下的 strict 和 noEmit，两者都为布尔值 true。",
	"tsconfig.json",
	"{}\n",
	'{"compilerOptions":{"strict":true,"noEmit":true}}\n',
	'{"compilerOptions":{"strict":"true","noEmit":true}}\n',
);

function save(file, data) {
	const path = join(root, file);
	if (checking) deepStrictEqual(JSON.parse(readFileSync(path, "utf8")), data, file);
	else writeFileSync(path, `${JSON.stringify(data, null, "\t")}\n`);
}
if (!checking) mkdirSync(join(root, "tasks"), { recursive: true });
for (const task of tasks) save(`tasks/${task.id}.json`, task);
save("controls.json", controls);
process.stdout.write(`${checking ? "checked" : "generated"} ${tasks.length} tasks\n`);
