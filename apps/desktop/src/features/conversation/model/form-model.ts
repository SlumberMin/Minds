/**
 * Safe model of an HTML `<form>` from a runtime `form` UI request.
 *
 * Why parse instead of render: the runtime sends a complete HTML document, and
 * injecting it would hand a model write access to the host DOM. Instead the
 * markup is parsed with `DOMParser` into an inert document (no script runs, no
 * events fire) and only a small, typed set of controls is extracted. The view
 * renders those controls with Minds' own components, so nothing from the
 * runtime ever becomes live markup.
 *
 * Scope is deliberately the subset the runtime actually emits (`tools/ask.ts`
 * builds plain form controls): text/number/range inputs, textareas, radio and
 * checkbox groups, selects, and hidden inputs. Anything else in the document is
 * ignored rather than guessed at.
 *
 * See ADR-0008 for why this exists and what was excluded until now.
 */

export type FormField =
	| {
			kind: "text";
			name: string;
			label: string;
			placeholder: string | null;
			required: boolean;
			/** Constraint metadata the runtime will enforce on submit. */
			minLength: number | null;
			maxLength: number | null;
			pattern: string | null;
			inputType: "text" | "email" | "url" | "number" | "range";
			min: number | null;
			max: number | null;
	  }
	| {
			kind: "textarea";
			name: string;
			label: string;
			placeholder: string | null;
			required: boolean;
	  }
	| {
			kind: "choice";
			name: string;
			label: string;
			/** `radio` allows one answer, `checkbox` many. */
			multiple: boolean;
			required: boolean;
			options: { value: string; label: string; disabled: boolean }[];
			/** Whether the host must offer a free-text "other" answer. */
			allowOther: boolean;
	  }
	| {
			kind: "select";
			name: string;
			label: string;
			multiple: boolean;
			required: boolean;
			options: { value: string; label: string; disabled: boolean }[];
	  }
	| { kind: "hidden"; name: string; value: string };

export interface ParsedForm {
	/** Visible fields, in document order. */
	fields: FormField[];
	/** Hidden inputs, submitted as-is. */
	hidden: { name: string; value: string }[];
	/** Anything that looked like a control but could not be modelled. */
	unsupported: string[];
}

const MAX_FORM_CHARS = 256 * 1024;
const MAX_FIELDS = 64;

/** Label text for a control, falling back to its name. */
function labelFor(element: Element, doc: Document): string {
	const id = element.getAttribute("id");
	if (id) {
		const explicit = doc.querySelector(`label[for="${CSS.escape(id)}"]`);
		const text = explicit?.textContent?.trim();
		if (text) return text;
	}
	const wrapping = element.closest("label");
	const text = wrapping?.textContent?.trim();
	if (text) return text;
	const aria = element.getAttribute("aria-label")?.trim();
	if (aria) return aria;
	return element.getAttribute("name") ?? "";
}

function boolAttr(element: Element, name: string): boolean {
	return element.hasAttribute(name);
}

function numberAttr(element: Element, name: string): number | null {
	const raw = element.getAttribute(name);
	if (raw === null) return null;
	const value = Number(raw);
	return Number.isFinite(value) ? value : null;
}

/**
 * Parse a runtime form document. Returns `null` when the document has no form,
 * so the caller can cancel instead of showing an empty card.
 */
export function parseRuntimeForm(html: string): ParsedForm | null {
	if (html.length === 0 || html.length > MAX_FORM_CHARS) return null;

	// `DOMParser` produces an inert document: scripts do not execute, images do
	// not load, and inline event handlers never fire.
	const doc = new DOMParser().parseFromString(html, "text/html");
	const form = doc.querySelector("form");
	if (!form) return null;

	const fields: FormField[] = [];
	const hidden: { name: string; value: string }[] = [];
	const unsupported: string[] = [];
	const seenGroups = new Set<string>();

	const elements = Array.from(form.querySelectorAll("input, textarea, select"));
	for (const element of elements) {
		if (fields.length + hidden.length >= MAX_FIELDS) {
			unsupported.push("表单控件过多，已截断");
			break;
		}
		const name = element.getAttribute("name")?.trim();
		if (!name) continue;
		const tag = element.tagName.toLowerCase();

		if (tag === "input") {
			const type = (element.getAttribute("type") ?? "text").toLowerCase();
			if (type === "hidden") {
				hidden.push({ name, value: element.getAttribute("value") ?? "" });
				continue;
			}
			if (type === "radio" || type === "checkbox") {
				const groupKey = `${type}:${name}`;
				if (seenGroups.has(groupKey)) continue;
				seenGroups.add(groupKey);
				const group = elements.filter(
					(candidate) =>
						candidate.tagName.toLowerCase() === "input" &&
						(candidate.getAttribute("type") ?? "").toLowerCase() === type &&
						candidate.getAttribute("name") === name,
				);
				const options = group.map((option) => ({
					value: option.getAttribute("value") ?? "",
					label: labelFor(option, doc),
					disabled: boolAttr(option, "disabled"),
				}));
				fields.push({
					kind: "choice",
					name,
					label: group[0] ? labelFor(group[0], doc) : name,
					multiple: type === "checkbox",
					required: group.some((option) => boolAttr(option, "required")),
					// The protocol: a group of two or more offers free text unless it
					// already has an option labelled "Other".
					allowOther:
						options.length >= 2 &&
						!options.some((option) => option.label.trim().toLowerCase() === "other"),
					options,
				});
				continue;
			}
			if (
				type === "text" ||
				type === "email" ||
				type === "url" ||
				type === "number" ||
				type === "range"
			) {
				fields.push({
					kind: "text",
					name,
					label: labelFor(element, doc),
					placeholder: element.getAttribute("placeholder"),
					required: boolAttr(element, "required"),
					minLength: numberAttr(element, "minlength"),
					maxLength: numberAttr(element, "maxlength"),
					pattern: element.getAttribute("pattern"),
					inputType: type,
					min: numberAttr(element, "min"),
					max: numberAttr(element, "max"),
				});
				continue;
			}
			unsupported.push(`input[type=${type}]`);
			continue;
		}

		if (tag === "textarea") {
			fields.push({
				kind: "textarea",
				name,
				label: labelFor(element, doc),
				placeholder: element.getAttribute("placeholder"),
				required: boolAttr(element, "required"),
			});
			continue;
		}

		// select
		const options = Array.from(element.querySelectorAll("option")).map((option) => ({
			value: option.getAttribute("value") ?? option.textContent?.trim() ?? "",
			label: option.textContent?.trim() ?? "",
			disabled: boolAttr(option, "disabled"),
		}));
		fields.push({
			kind: "select",
			name,
			label: labelFor(element, doc),
			multiple: boolAttr(element, "multiple"),
			required: boolAttr(element, "required"),
			options,
		});
	}

	return { fields, hidden, unsupported };
}

/** A submitted value, shaped as an HTML form would send it. */
export type FormValue = string | number | string[];

export type ValidationResult =
	| { ok: true; data: Record<string, FormValue> }
	| { ok: false; errors: { name: string; message: string }[] };

/**
 * Validate answers the way the runtime will, before sending them.
 *
 * The runtime rejects a whole `ask` call for one invalid field and offers no
 * round to correct it, so a host must check first (`docs/rpc.md`: "hosts must
 * enforce the form's constraints before sending").
 */
export function validateAnswers(
	form: ParsedForm,
	answers: Record<string, string | string[]>,
): ValidationResult {
	const errors: { name: string; message: string }[] = [];
	const data: Record<string, FormValue> = {};

	for (const entry of form.hidden) {
		data[entry.name] = entry.value;
	}

	for (const field of form.fields) {
		if (field.kind === "hidden") continue;
		const raw = answers[field.name];

		if (field.kind === "text" || field.kind === "textarea") {
			const value = typeof raw === "string" ? raw : "";
			// A whitespace-only text answer counts as empty, as the runtime does.
			if (field.required && value.trim().length === 0) {
				errors.push({ name: field.name, message: `${field.label || field.name} 必填` });
				continue;
			}
			if (field.kind === "text" && field.inputType === "number") {
				if (value.trim().length === 0) {
					data[field.name] = "";
					continue;
				}
				const numeric = Number(value);
				if (!Number.isFinite(numeric)) {
					errors.push({ name: field.name, message: `${field.label || field.name} 需要数字` });
					continue;
				}
				if (field.min !== null && numeric < field.min) {
					errors.push({ name: field.name, message: `不能小于 ${field.min}` });
					continue;
				}
				if (field.max !== null && numeric > field.max) {
					errors.push({ name: field.name, message: `不能大于 ${field.max}` });
					continue;
				}
				data[field.name] = numeric;
				continue;
			}
			if (field.kind === "text") {
				if (field.minLength !== null && value.length < field.minLength) {
					errors.push({ name: field.name, message: `至少 ${field.minLength} 个字符` });
					continue;
				}
				if (field.maxLength !== null && value.length > field.maxLength) {
					errors.push({ name: field.name, message: `至多 ${field.maxLength} 个字符` });
					continue;
				}
				if (field.pattern !== null && value.length > 0) {
					// An invalid pattern is ignored by the runtime, so mirror that.
					let matches = true;
					try {
						matches = new RegExp(`^(?:${field.pattern})$`).test(value);
					} catch {
						matches = true;
					}
					if (!matches) {
						errors.push({ name: field.name, message: `格式不符合 ${field.pattern}` });
						continue;
					}
				}
				if (field.inputType === "email" && value.length > 0 && !/^[^@\s]+@[^@\s]+$/.test(value)) {
					errors.push({ name: field.name, message: "不是有效的邮箱地址" });
					continue;
				}
				if (field.inputType === "url" && value.length > 0) {
					try {
						new URL(value);
					} catch {
						errors.push({ name: field.name, message: "不是有效的链接" });
						continue;
					}
				}
			}
			data[field.name] = value;
			continue;
		}

		// Choice and select share the same answer shapes.
		const selected = Array.isArray(raw) ? raw : typeof raw === "string" && raw ? [raw] : [];
		if (field.required && selected.length === 0) {
			errors.push({ name: field.name, message: `${field.label || field.name} 需要选择` });
			continue;
		}
		const options = field.options.map((option) => option.value);
		const unknown = selected.filter((value) => !options.includes(value));
		// A value that is not an option is the free-text "Other" answer, which the
		// runtime accepts only when the group permits it.
		const allowsFreeText =
			(field.kind === "choice" && field.allowOther) || (field.kind === "select" && !field.multiple);
		if (unknown.length > 1 || (unknown.length === 1 && !allowsFreeText)) {
			errors.push({ name: field.name, message: "包含了无效选项" });
			continue;
		}

		const multiple = field.kind === "choice" ? field.multiple : field.multiple;
		if (!multiple && selected.length > 1) {
			errors.push({ name: field.name, message: "只能选一个" });
			continue;
		}
		data[field.name] = multiple ? selected : (selected[0] ?? "");
	}

	if (errors.length > 0) return { ok: false, errors };
	return { ok: true, data };
}
