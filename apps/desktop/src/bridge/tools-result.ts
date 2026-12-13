import { asBooleanField, asStringField } from "./parse";
import { count, json, list, nonempty, object, oneOf, timestamp } from "./tools-parse";

function status(value: unknown, path: string) {
	const record = object(value, path);
	const type = oneOf(record.type, `${path}.type`, ["success", "error", "cancelled", "timed-out"]);
	if (type !== "error") return { type };
	return {
		type,
		code: nonempty(record.code, `${path}.code`),
		recoverable: asBooleanField(record, "recoverable", path),
	};
}

function content(value: unknown, path: string) {
	const record = object(value, path);
	const type = oneOf(record.type, `${path}.type`, ["text", "json", "image", "file", "resource"]);
	switch (type) {
		case "text":
			return { type, text: asStringField(record, "text", path) };
		case "json":
			return { type, data: json(record.data, `${path}.data`) };
		case "image":
		case "file":
			return { type, artifact_id: nonempty(record.artifact_id, `${path}.artifact_id`) };
		case "resource":
			return { type, uri: asStringField(record, "uri", path) };
	}
}

function metadata(value: unknown, path: string) {
	const record = object(value, path);
	const exitCode = record.exitCode;
	if (
		exitCode !== undefined &&
		(typeof exitCode !== "number" ||
			!Number.isInteger(exitCode) ||
			exitCode < -2147483648 ||
			exitCode > 2147483647)
	) {
		throw new Error(`${path}.exitCode 应为 32 位整数`);
	}
	return {
		durationMs: count(record.durationMs, `${path}.durationMs`),
		...(exitCode === undefined ? {} : { exitCode }),
		...(record.toolVersion === undefined
			? {}
			: { toolVersion: asStringField(record, "toolVersion", path) }),
		...(record.executor === undefined ? {} : { executor: asStringField(record, "executor", path) }),
	};
}

function artifact(value: unknown, path: string) {
	const record = object(value, path);
	return {
		id: nonempty(record.id, `${path}.id`),
		name: asStringField(record, "name", path),
		mimeType: asStringField(record, "mimeType", path),
		size: count(record.size, `${path}.size`),
		path: asStringField(record, "path", path),
		createdAt: timestamp(record.createdAt, `${path}.createdAt`),
	};
}

export function parseResult(value: unknown, path = "result") {
	const record = object(value, path);
	return {
		status: status(record.status, `${path}.status`),
		content: list(record.content, `${path}.content`, content),
		metadata: metadata(record.metadata, `${path}.metadata`),
		artifacts:
			record.artifacts === undefined ? [] : list(record.artifacts, `${path}.artifacts`, artifact),
	};
}

function step(value: unknown, path: string) {
	const record = object(value, path);
	const stepId = nonempty(record.stepId, `${path}.stepId`);
	const status = oneOf(record.status, `${path}.status`, ["success", "skipped", "error"]);
	if (status === "success") {
		const output = parseResult(record.output, `${path}.output`);
		if (output.status.type !== "success") throw new Error(`${path} 步骤与工具状态不一致`);
		return { stepId, status, output };
	}
	if (record.output !== null) throw new Error(`${path}.output 应为 null`);
	if (status === "error") {
		return { stepId, status, output: null, message: asStringField(record, "message", path) };
	}
	return { stepId, status, output: null };
}

export function parseRecipeResult(value: unknown) {
	const record = object(value, "recipe");
	const stepResults = list(record.stepResults, "recipe.stepResults", step);
	if (
		!stepResults.length ||
		new Set(stepResults.map((s) => s.stepId)).size !== stepResults.length
	) {
		throw new Error("配方执行结果为空或步骤重复");
	}
	return { stepResults };
}

export type ExecutionResult = ReturnType<typeof parseResult>;
export type RecipeResult = ReturnType<typeof parseRecipeResult>;
