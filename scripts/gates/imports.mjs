import { posix } from "node:path";
import { parseSync } from "vite";

const BRIDGE = "apps/desktop/src/bridge/";
const EXTENSIONS = [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

export function isModule(path) {
	return EXTENSIONS.includes(posix.extname(path));
}

function specifier(node) {
	if (node?.type === "Literal" && typeof node.value === "string") return node.value;
	if (node?.type === "TSAsExpression" || node?.type === "TSSatisfiesExpression") {
		return specifier(node.expression);
	}
	if (node?.type === "TemplateLiteral") return node.quasis[0]?.value.cooked;
	if (node?.type === "BinaryExpression" && node.operator === "+") {
		return (specifier(node.left) ?? "") + (specifier(node.right) ?? "");
	}
}

// Vite's parser handles TS, JSX, escapes and comments. Check type-only imports
// at boundaries too, but only static values create eager dependency cycles.
export function moduleImports(path, source) {
	const { program, errors } = parseSync(path, source);
	if (errors.length) throw new Error(`${path}: ${errors[0].message}`);
	const imports = [];
	function add(node, kind) {
		const name = specifier(node);
		if (name) imports.push({ name, kind });
	}
	function visit(node) {
		if (!node || typeof node !== "object") return;
		switch (node.type) {
			case "ImportDeclaration":
			case "ExportNamedDeclaration":
			case "ExportAllDeclaration": {
				const typeOnly =
					node.importKind === "type" ||
					node.exportKind === "type" ||
					(node.specifiers?.length &&
						node.specifiers.every(
							(entry) => entry.importKind === "type" || entry.exportKind === "type",
						));
				add(node.source, typeOnly ? "type" : "static");
				break;
			}
			case "ImportExpression":
				add(node.source, "dynamic");
				break;
			case "TSImportType":
				add(node.source, "type");
				break;
			case "TSImportEqualsDeclaration":
				add(node.moduleReference.expression, node.importKind === "type" ? "type" : "static");
				break;
			case "CallExpression":
				if (node.callee.name === "require") add(node.arguments[0], "static");
				break;
		}
		for (const child of Object.values(node)) visit(child);
	}
	visit(program);
	return imports;
}

function layerViolation(path, name) {
	if (!path.startsWith(BRIDGE) && /^@tauri-apps\/api(?:[/?#]|$)/.test(name)) {
		return `only bridge/ may import ${name}`;
	}
	const resolved = name.startsWith(".") ? posix.join(posix.dirname(path), name) : name;
	if (path.startsWith("packages/")) {
		const pkg = path.split("/").slice(0, 2).join("/");
		if (name.startsWith(".") && resolved !== pkg && !resolved.startsWith(`${pkg}/`)) {
			return `package imports outside itself: ${name}`;
		}
		if (
			/^@minds\/desktop(?:\/|$)/.test(name) ||
			name.startsWith("apps/") ||
			name.includes("apps/desktop")
		) {
			return `package imports the app: ${name}`;
		}
		if (/^@minds\/[^/]+\/src(?:\/|$)/.test(name)) {
			return `deep import into another package: ${name}`;
		}
	} else if (resolved.startsWith("apps/") && !resolved.startsWith("apps/desktop/")) {
		return `app imports another app: ${name}`;
	}
}

function localModule(path, name, modules, entryPoints) {
	const [specifier] = name.split(/[?#]/);
	const base = specifier.startsWith(".")
		? posix.join(posix.dirname(path), specifier)
		: entryPoints.get(specifier);
	if (!base) return;
	if (modules.has(base)) return base;
	const stem = base.replace(/\.[cm]?jsx?$/, "");
	for (const ext of EXTENSIONS) {
		if (modules.has(stem + ext)) return stem + ext;
		if (modules.has(`${base}/index${ext}`)) return `${base}/index${ext}`;
	}
}

export function checkImports(modules, entryPoints = new Map()) {
	const violations = [];
	const graph = new Map();
	for (const [path, imports] of modules) {
		const edges = new Set();
		for (const { name, kind } of imports) {
			const message = layerViolation(path, name);
			if (message) violations.push({ path, rule: "dependency-direction", message });
			if (kind !== "static") continue;
			const target = localModule(path, name, modules, entryPoints);
			if (target) edges.add(target);
		}
		graph.set(path, edges);
	}

	const visited = new Set();
	const stack = [];
	function visit(path) {
		if (visited.has(path)) return;
		visited.add(path);
		stack.push(path);
		for (const target of graph.get(path)) {
			const start = stack.indexOf(target);
			if (start === -1) visit(target);
			else {
				const message = [...stack.slice(start), target].join(" -> ");
				violations.push({ path, rule: "import-cycle", message });
			}
		}
		stack.pop();
	}
	for (const path of graph.keys()) visit(path);
	return violations;
}
