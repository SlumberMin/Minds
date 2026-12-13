import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";
import {
	asArrayField,
	asBooleanField,
	asNullableStringField,
	asNumberField,
	asRecord,
	asStringArrayField,
	asStringField,
} from "./parse";

export interface PolicySource {
	name: string;
	tokens: number;
	kept: number;
	dropped: number;
}
export interface PolicyVerdict {
	claim: string;
	status: "satisfied" | "missing" | "contradicted";
	detail: string;
}
export interface TurnPolicy {
	model: { provider: string; modelId: string; selected: boolean } | null;
	kind: string;
	turnId: string | null;
	inherited: boolean;
	addedTokens: number;
	capabilities: string[];
	expected: string[];
	sources: PolicySource[];
	verdicts: PolicyVerdict[];
}

function count(field: Record<string, unknown>, key: string): number {
	const n = asNumberField(field, key, "turnPolicy");
	if (n < 0 || !Number.isSafeInteger(n)) throw new Error("无效的上下文计数");
	return n;
}

export function parseTurnPolicy(value: unknown): TurnPolicy | null {
	if (value === null) return null;
	const row = asRecord(value, "turnPolicy");
	const model = row.model === null ? null : asRecord(row.model, "model");
	const sources = asArrayField(row, "sources", "turnPolicy").map((item) => {
		const source = asRecord(item, "source");
		return {
			name: asStringField(source, "name", "source"),
			tokens: count(source, "tokens"),
			kept: count(source, "kept"),
			dropped: count(source, "dropped"),
		};
	});
	const verdicts = asArrayField(row, "verdicts", "turnPolicy").map((item): PolicyVerdict => {
		if (!Array.isArray(item) || item.length !== 3) throw new Error("无效的验证结果");
		const [claim, status, detail]: unknown[] = item;
		if (
			typeof claim !== "string" ||
			typeof detail !== "string" ||
			(status !== "satisfied" && status !== "missing" && status !== "contradicted")
		)
			throw new Error("未知验证状态");
		return { claim, status, detail };
	});
	return {
		model: model && {
			provider: asStringField(model, "provider", "model"),
			modelId: asStringField(model, "modelId", "model"),
			selected: asBooleanField(model, "selected", "model"),
		},
		kind: asStringField(row, "kind", "turnPolicy"),
		turnId: asNullableStringField(row, "turnId", "turnPolicy"),
		inherited: asBooleanField(row, "inherited", "turnPolicy"),
		addedTokens: count(row, "addedTokens"),
		capabilities: asStringArrayField(row, "capabilities", "turnPolicy"),
		expected: asStringArrayField(row, "expected", "turnPolicy"),
		sources,
		verdicts,
	};
}

export async function readTurnPolicy(sessionId: string): Promise<TurnPolicy | null> {
	if (!isTauriHost) return null;
	return parseTurnPolicy(await invoke<unknown>("turn_policy", { sessionId }));
}
