import type { JsonValue } from "@minds/runtime-contract";
import { toolInputs } from "../api/tools-api";
import type { ToolManifest } from "./tools-store";

const LABELS = new Map(
	Object.entries({
		url: "网页地址",
		prompt: "想提取的内容",
		query: "搜索词",
		notebook_path: "笔记本路径",
		cell_id: "单元格编号",
		new_source: "新内容",
		cell_type: "单元格类型",
		edit_mode: "编辑方式",
		focus: "优先查看的文件",
		token_budget: "内容长度上限（用量）",
		cwd: "工作目录",
		porcelain: "使用简洁格式",
		staged: "只看已暂存的改动",
		file: "文件路径",
		pattern: "查找内容（支持正则表达式）",
		max_depth: "最多查找层数",
		max_results: "最多返回条数",
		file_pattern: "文件名匹配规则",
		case_insensitive: "忽略大小写",
		path: "文件路径",
		compute_hash: "计算文件校验值",
		input: "原图路径",
		output: "保存路径",
		width: "宽度（像素）",
		height: "高度（像素）",
		maintain_aspect: "保持原图比例",
		type: "项目类型",
		filter: "测试名称筛选",
		limit: "最多返回条数",
		name: "控件名称",
		automation_id: "控件标识",
		control_type: "控件类型",
		text: "要输入的文字",
		title: "窗口标题",
		x: "横坐标",
		y: "纵坐标",
		keys: "按键或组合键",
		button: "鼠标按键",
		double: "双击",
	}),
);

const OPTIONS = new Map(
	Object.entries({
		auto: "自动识别",
		replace: "替换",
		insert: "插入",
		delete: "删除",
		code: "代码",
		markdown: "Markdown 文本",
		left: "左键",
		right: "右键",
		middle: "中键",
	}),
);

export interface InputField {
	key: string;
	label: string;
	hint: string;
	required: boolean;
	type: "string" | "integer" | "number" | "boolean" | "lines";
	choices?: { key: string; label: string }[];
}

function record(value: JsonValue | undefined): value is Record<string, JsonValue> {
	return value !== null && typeof value === "object" && !Array.isArray(value);
}

// Only render fields we can round-trip. The original object editor and host
// schema validation remain available for nested or conditional inputs.
export function inputFields(tool: ToolManifest): InputField[] | null {
	const schema = tool.inputSchema;
	if (
		!record(schema) ||
		!record(schema.properties) ||
		(schema.type !== undefined && schema.type !== "object")
	)
		return null;
	if (["oneOf", "allOf", "anyOf", "if", "$ref"].some((key) => Object.hasOwn(schema, key)))
		return null;
	const required = schema.required ?? [];
	const props = schema.properties;
	if (
		!Array.isArray(required) ||
		!required.every((key) => typeof key === "string" && Object.hasOwn(props, key))
	)
		return null;
	const native = tool.executor.type === "native" && tool.executor.function === tool.id;
	const fields: InputField[] = [];
	for (const [key, prop] of Object.entries(props)) {
		if (!record(prop) || !key.trim()) return null;
		if (prop.type === "lines") return null;
		const type =
			prop.type === "array" && record(prop.items) && prop.items.type === "string"
				? "lines"
				: prop.type;
		if (
			type !== "string" &&
			type !== "integer" &&
			type !== "number" &&
			type !== "boolean" &&
			type !== "lines"
		)
			return null;
		let choices: InputField["choices"];
		if (prop.enum !== undefined) {
			const values = prop.enum;
			if (
				type !== "string" ||
				!Array.isArray(values) ||
				!values.length ||
				!values.every((item): item is string => typeof item === "string" && item !== "")
			)
				return null;
			choices = values.map((key) => ({ key, label: native ? (OPTIONS.get(key) ?? key) : key }));
		}
		const local =
			native && key === "pattern" && tool.id === "find_files"
				? "文件名（如 *.txt）"
				: native && LABELS.get(key);
		const title = typeof prop.title === "string" ? prop.title.trim() : "";
		const hint = typeof prop.description === "string" ? prop.description.trim() : "";
		fields.push({
			key,
			label: local || title || key,
			hint: local ? "" : hint,
			type,
			required: required.includes(key),
			choices,
		});
	}
	return fields.sort((a, b) => Number(b.required) - Number(a.required));
}

export function formInput(fields: InputField[], values: ReadonlyMap<string, string>) {
	const entries: [string, unknown][] = [];
	for (const field of fields) {
		const value = values.get(field.key) ?? "";
		if (!value.trim()) {
			if (field.required) throw new Error(`请填写「${field.label}」。`);
			continue;
		}
		let parsed: unknown = value;
		if (field.type === "integer" || field.type === "number") {
			const number = Number(value);
			if (!Number.isFinite(number) || (field.type === "integer" && !Number.isSafeInteger(number))) {
				throw new Error(
					`「${field.label}」请填写有效的${field.type === "integer" ? "整数" : "数字"}。`,
				);
			}
			parsed = number;
		} else if (field.type === "boolean") {
			if (value !== "true" && value !== "false") throw new Error(`请重新选择「${field.label}」。`);
			parsed = value === "true";
		} else if (field.type === "lines") {
			parsed = value.split(/\r?\n/).filter((s) => s.trim());
		}
		if (field.choices && !field.choices.some((choice) => choice.key === value))
			throw new Error(`请重新选择「${field.label}」。`);
		entries.push([field.key, parsed]);
	}
	return toolInputs(Object.fromEntries(entries));
}

export function jsonInput(text: string) {
	try {
		return toolInputs(JSON.parse(text));
	} catch {
		throw new Error("输入需要是一个 JSON 对象，请检查大括号、双引号和逗号。");
	}
}
