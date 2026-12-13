import { Button } from "@minds/ui";
import { Play } from "lucide-react";
import { useId, useMemo, useState } from "react";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { formInput, type InputField, inputFields, jsonInput } from "../model/tool-inputs";
import { errorText, type ToolManifest, useToolsStore } from "../model/tools-store";
import { SlowNotice } from "./kit";

const YES_NO = [
	{ key: "true", label: "是" },
	{ key: "false", label: "否" },
];

function Field({
	field,
	value,
	change,
}: {
	field: InputField;
	value: string;
	change: (value: string) => void;
}) {
	const choices = field.type === "boolean" ? YES_NO : field.choices;
	const id = useId();
	const props = {
		id,
		className: "tools-field",
		value,
		required: field.required,
		"aria-label": field.label,
	};
	return (
		<label htmlFor={id} className="flex min-w-0 flex-col gap-1.5 text-xs [overflow-wrap:anywhere]">
			<span>
				{field.label}　
				<span className="text-2xs text-muted-foreground">{field.required ? "必填" : "选填"}</span>
			</span>
			{choices ? (
				<select {...props} onChange={(e) => change(e.target.value)}>
					<option value="">{field.required ? "请选择" : "使用默认值"}</option>
					{choices.map((item) => (
						<option key={item.key} value={item.key}>
							{item.label}
						</option>
					))}
				</select>
			) : field.type === "lines" || field.key === "new_source" || field.key === "text" ? (
				<textarea {...props} rows={3} onChange={(e) => change(e.target.value)} />
			) : (
				<input
					{...props}
					inputMode={
						field.type === "integer" ? "numeric" : field.type === "number" ? "decimal" : "text"
					}
					placeholder={
						field.type === "integer"
							? "请输入整数"
							: field.type === "number"
								? "请输入数字"
								: undefined
					}
					onChange={(e) => change(e.target.value)}
				/>
			)}
			{field.hint && <span className="text-muted-foreground">{field.hint}</span>}
			{field.type === "lines" && <span className="text-muted-foreground">每行填写一项</span>}
		</label>
	);
}

export function ToolForm({ tool }: { tool: ToolManifest }) {
	const sessionId = useConversationStore((s) => s.sessionId);
	const { execute, isExecuting, resultToolId } = useToolsStore();
	const fields = useMemo(() => inputFields(tool), [tool]);
	const [values, setValues] = useState(new Map<string, string>());
	const [error, setError] = useState<string | null>(null);
	const [advanced, setAdvanced] = useState(false);
	const [raw, setRaw] = useState<string | null>(null);
	const running = isExecuting && resultToolId === tool.id;
	const visible = advanced || fields === null;

	function run() {
		if (isExecuting) return;
		try {
			const args = visible ? jsonInput(raw ?? "{}") : formInput(fields, values);
			setError(null);
			void execute(tool.id, args, sessionId);
		} catch (err) {
			setError(errorText(err));
		}
	}

	function changeEditor() {
		try {
			if (!advanced && fields && raw === null) {
				const supplied = fields.filter((field) => values.get(field.key)?.trim());
				setRaw(JSON.stringify(formInput(supplied, values), null, 2));
			}
			setError(null);
			setAdvanced(!advanced);
		} catch (err) {
			setError(errorText(err));
		}
	}

	return (
		<section aria-label="运行工具" className="flex flex-col gap-3">
			<div className="flex flex-wrap items-center justify-between gap-1">
				<h3 className="font-medium">运行前填写</h3>
				{fields && (
					<Button variant="ghost" size="sm" disabled={running} onClick={changeEditor}>
						{advanced ? "返回表单" : "高级输入"}
					</Button>
				)}
			</div>
			<fieldset disabled={running} className="flex min-w-0 flex-col gap-3">
				{visible ? (
					<>
						<p className="text-xs text-muted-foreground">
							{fields
								? "只提交下方内容，返回表单可继续编辑原来的填写内容。"
								: "这个工具使用自定义输入格式。展开「技术详情」查看要求，再填写 JSON 对象。"}
						</p>
						<textarea
							aria-label="输入参数 JSON"
							rows={5}
							spellCheck={false}
							className="tools-field font-mono"
							value={raw ?? "{}"}
							onChange={(e) => {
								setRaw(e.target.value);
								setError(null);
							}}
						/>
					</>
				) : fields.length === 0 ? (
					<p className="text-xs text-muted-foreground">无需填写内容，可以直接运行。</p>
				) : (
					fields.map((field) => (
						<Field
							key={field.key}
							field={field}
							value={values.get(field.key) ?? ""}
							change={(value) => {
								setValues(new Map(values).set(field.key, value));
								setError(null);
								setRaw(null);
							}}
						/>
					))
				)}
			</fieldset>
			{error && (
				<p role="alert" className="text-xs text-destructive">
					{error}
				</p>
			)}
			<div className="flex flex-wrap items-center gap-3">
				<Button
					variant="primary"
					size="lg"
					disabled={isExecuting}
					onClick={run}
					icon={<Play size={14} strokeWidth={1.5} aria-hidden="true" />}
				>
					{running ? "运行中…" : "运行工具"}
				</Button>
				<p className="text-xs text-muted-foreground">
					{isExecuting && !running
						? "另一个工具正在运行，请稍候。"
						: sessionId
							? "使用当前对话的工作目录。"
							: "未关联对话，建议填写完整文件路径。"}
				</p>
			</div>
			{running && <SlowNotice label="工具还在运行，请勿重复提交。" />}
		</section>
	);
}
