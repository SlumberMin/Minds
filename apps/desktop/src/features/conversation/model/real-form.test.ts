import { describe, expect, it } from "vitest";
import { parseRuntimeForm, validateAnswers } from "./form-model";

/**
 * The exact HTML OMP 19.4.6 sent for an `ask` call, captured from a real turn.
 *
 * Kept verbatim so a change in how the runtime builds forms shows up here: the
 * parser must keep producing a usable field model, and answers must keep
 * validating, or the form card silently degrades to a cancel button.
 */
const REAL_ASK_FORM = `<form>
  <fieldset>
    <legend>Target platform</legend>
    <label><input type="radio" name="platform" value="windows" checked> Windows</label>
    <label><input type="radio" name="platform" value="macos"> macOS</label>
  </fieldset>
</form>`;

describe("real OMP ask form", () => {
	it("parses into one radio group with both options", () => {
		const form = parseRuntimeForm(REAL_ASK_FORM);
		expect(form).not.toBeNull();
		expect(form?.fields).toHaveLength(1);
		const field = form?.fields[0];
		expect(field).toMatchObject({ kind: "choice", name: "platform", multiple: false });
		if (field?.kind === "choice") {
			expect(field.options.map((option) => option.value)).toEqual(["windows", "macos"]);
			expect(field.options.map((option) => option.label)).toEqual(["Windows", "macOS"]);
			// Two options, neither labelled "Other", so free text is offered.
			expect(field.allowOther).toBe(true);
		}
	});

	it("accepts either option and a free-text answer", () => {
		const form = parseRuntimeForm(REAL_ASK_FORM);
		if (!form) throw new Error("must parse");
		expect(validateAnswers(form, { platform: "windows" }).ok).toBe(true);
		expect(validateAnswers(form, { platform: "macos" }).ok).toBe(true);
		expect(validateAnswers(form, { platform: "linux" }).ok).toBe(true);
	});
});
