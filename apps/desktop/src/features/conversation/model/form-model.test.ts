import { describe, expect, it } from "vitest";
import { parseRuntimeForm, validateAnswers } from "./form-model";

/** A form shaped like the ones `tools/ask.ts` emits. */
const SIMPLE = `
<form>
  <label for="version">Version</label>
  <input id="version" name="version" type="text" required minlength="1" maxlength="10">
  <label>Notes <textarea name="notes" placeholder="optional"></textarea></label>
  <input type="hidden" name="session" value="abc">
  <button type="submit">Go</button>
</form>`;

const CHOICE = `
<form>
  <fieldset>
    <legend>Target</legend>
    <label><input type="radio" name="target" value="win" required> Windows</label>
    <label><input type="radio" name="target" value="mac"> macOS</label>
  </fieldset>
  <label><input type="checkbox" name="features" value="ts"> TypeScript</label>
  <label><input type="checkbox" name="features" value="lint"> Lint</label>
</form>`;

describe("parseRuntimeForm", () => {
	it("extracts text, textarea and hidden inputs", () => {
		const form = parseRuntimeForm(SIMPLE);
		expect(form).not.toBeNull();
		expect(form?.fields.map((field) => field.kind)).toEqual(["text", "textarea"]);
		expect(form?.hidden).toEqual([{ name: "session", value: "abc" }]);
	});

	it("reads labels, required and length constraints", () => {
		const form = parseRuntimeForm(SIMPLE);
		const version = form?.fields[0];
		expect(version).toMatchObject({
			kind: "text",
			name: "version",
			label: "Version",
			required: true,
			minLength: 1,
			maxLength: 10,
		});
	});

	it("groups radios and checkboxes by name", () => {
		const form = parseRuntimeForm(CHOICE);
		const target = form?.fields.find((field) => field.name === "target");
		const features = form?.fields.find((field) => field.name === "features");
		expect(target).toMatchObject({ kind: "choice", multiple: false, required: true });
		expect(features).toMatchObject({ kind: "choice", multiple: true, required: false });
		if (target?.kind === "choice") {
			expect(target.options.map((option) => option.value)).toEqual(["win", "mac"]);
		}
	});

	it("offers free-text 'Other' only for groups of two or more", () => {
		const two = parseRuntimeForm(CHOICE);
		const target = two?.fields.find((field) => field.kind === "choice" && field.name === "target");
		expect(target?.kind === "choice" && target.allowOther).toBe(true);

		const one = parseRuntimeForm(
			`<form><input type="radio" name="only" value="a"><label>Only</label></form>`,
		);
		const only = one?.fields[0];
		expect(only?.kind === "choice" && only.allowOther).toBe(false);
	});

	it("does not offer 'Other' when an option is already labelled that way", () => {
		const form = parseRuntimeForm(
			`<form>
				<label><input type="radio" name="t" value="a"> A</label>
				<label><input type="radio" name="t" value="other"> Other</label>
			</form>`,
		);
		const field = form?.fields[0];
		expect(field?.kind === "choice" && field.allowOther).toBe(false);
	});

	it("parses a select with options", () => {
		const form = parseRuntimeForm(
			`<form><select name="mode"><option value="a">A</option><option value="b">B</option></select></form>`,
		);
		const field = form?.fields[0];
		expect(field).toMatchObject({ kind: "select", name: "mode" });
		if (field?.kind === "select") {
			expect(field.options.map((option) => option.value)).toEqual(["a", "b"]);
		}
	});

	it("returns null when there is no form element", () => {
		expect(parseRuntimeForm("<div>nothing</div>")).toBeNull();
		expect(parseRuntimeForm("")).toBeNull();
	});

	it("refuses an oversized document instead of parsing it", () => {
		const huge = `<form>${"<input name='x'>".repeat(20000)}</form>`;
		expect(parseRuntimeForm(huge)).toBeNull();
	});

	it("records unsupported control types rather than guessing", () => {
		const form = parseRuntimeForm(`<form><input type="date" name="when"></form>`);
		expect(form?.unsupported).toContain("input[type=date]");
		expect(form?.fields).toHaveLength(0);
	});

	it("never executes inline handlers or scripts", () => {
		// A parser that ran scripts would be a code-execution hole; DOMParser is
		// inert, and this asserts the dangerous content is simply not modelled.
		const form = parseRuntimeForm(
			`<form onsubmit="alert(1)"><script>alert(2)</script><input name="x"></form>`,
		);
		expect(form?.fields).toHaveLength(1);
		expect(JSON.stringify(form)).not.toContain("alert");
	});
});

describe("validateAnswers", () => {
	const form = parseRuntimeForm(SIMPLE);
	if (!form) throw new Error("fixture must parse");

	it("accepts a valid answer and includes hidden values", () => {
		const result = validateAnswers(form, { version: "1.0.0", notes: "" });
		expect(result.ok).toBe(true);
		if (result.ok) {
			expect(result.data).toEqual({ version: "1.0.0", notes: "", session: "abc" });
		}
	});

	it("rejects a missing required field", () => {
		const result = validateAnswers(form, { version: "   ", notes: "" });
		expect(result.ok).toBe(false);
		if (!result.ok) expect(result.errors[0]?.name).toBe("version");
	});

	it("enforces min and max length", () => {
		const tooLong = validateAnswers(form, { version: "12345678901", notes: "" });
		expect(tooLong.ok).toBe(false);
	});

	const choice = parseRuntimeForm(CHOICE);
	if (!choice) throw new Error("fixture must parse");

	it("requires a value for a required radio group", () => {
		const result = validateAnswers(choice, { target: "", features: [] });
		expect(result.ok).toBe(false);
	});

	it("accepts one radio value", () => {
		const result = validateAnswers(choice, { target: "win", features: ["ts", "lint"] });
		expect(result.ok).toBe(true);
		if (result.ok) {
			expect(result.data.target).toBe("win");
			expect(result.data.features).toEqual(["ts", "lint"]);
		}
	});

	it("accepts a free-text answer where a group allows one", () => {
		const result = validateAnswers(choice, { target: "linux", features: [] });
		expect(result.ok).toBe(true);
		if (result.ok) expect(result.data.target).toBe("linux");
	});

	it("rejects more than one value for a single-choice group", () => {
		const result = validateAnswers(choice, { target: ["win", "mac"], features: [] });
		expect(result.ok).toBe(false);
	});

	it("rejects a number that is not numeric", () => {
		const numeric = parseRuntimeForm(
			`<form><input type="number" name="count" min="1" max="10"></form>`,
		);
		if (!numeric) throw new Error("fixture must parse");
		expect(validateAnswers(numeric, { count: "abc" }).ok).toBe(false);
		expect(validateAnswers(numeric, { count: "11" }).ok).toBe(false);
		const ok = validateAnswers(numeric, { count: "5" });
		expect(ok.ok).toBe(true);
		if (ok.ok) expect(ok.data.count).toBe(5);
	});

	it("rejects an invalid email", () => {
		const email = parseRuntimeForm(`<form><input type="email" name="to"></form>`);
		if (!email) throw new Error("fixture must parse");
		expect(validateAnswers(email, { to: "nope" }).ok).toBe(false);
		expect(validateAnswers(email, { to: "a@b.c" }).ok).toBe(true);
	});

	it("enforces a pattern the runtime would enforce", () => {
		const patterned = parseRuntimeForm(
			`<form><input type="text" name="code" pattern="[A-Z]{3}"></form>`,
		);
		if (!patterned) throw new Error("fixture must parse");
		expect(validateAnswers(patterned, { code: "abc" }).ok).toBe(false);
		expect(validateAnswers(patterned, { code: "ABC" }).ok).toBe(true);
	});

	it("ignores an invalid pattern instead of failing the form", () => {
		// The runtime ignores an invalid pattern; mirroring that avoids blocking
		// a form that OMP would accept.
		const bad = parseRuntimeForm(`<form><input type="text" name="x" pattern="["></form>`);
		if (!bad) throw new Error("fixture must parse");
		expect(validateAnswers(bad, { x: "anything" }).ok).toBe(true);
	});
});
