import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Button, IconButton } from "./button";
import { Switch } from "./switch";
import { TextField } from "./text-field";

describe("control primitives", () => {
	it("marks a busy button, blocks it and hides the label text", () => {
		const html = renderToStaticMarkup(<Button loading>保存</Button>);
		expect(html).toContain('aria-busy="true"');
		expect(html).toContain("disabled");
		expect(html).toContain("minds-loading-dot");
		// The visible label is replaced by the dots; the name survives as
		// aria-label so assistive tech still announces what is happening.
		expect(html).not.toContain(">保存<");
		expect(html).toContain('aria-label="保存"');
	});

	it("keeps the label for screen readers while busy", () => {
		const html = renderToStaticMarkup(
			<Button loading loadingLabel="正在保存">
				保存
			</Button>,
		);
		expect(html).toContain("正在保存");
	});

	it("gives every button the shared press feedback class", () => {
		const html = renderToStaticMarkup(<Button variant="primary">提交</Button>);
		expect(html).toContain("minds-pressable");
		expect(html).toContain("bg-primary");
	});

	it("labels an icon button for assistive tech", () => {
		const html = renderToStaticMarkup(
			<IconButton label="刷新">
				<span>R</span>
			</IconButton>,
		);
		expect(html).toContain('aria-label="刷新"');
		expect(html).toContain('title="刷新"');
	});

	it("reflects switch state for assistive tech", () => {
		const on = renderToStaticMarkup(<Switch checked onCheckedChange={() => {}} label="允许" />);
		const off = renderToStaticMarkup(
			<Switch checked={false} onCheckedChange={() => {}} label="允许" />,
		);
		expect(on).toContain('role="switch"');
		expect(on).toContain('aria-checked="true"');
		expect(off).toContain('aria-checked="false"');
		expect(on).toContain('data-state="on"');
	});

	it("binds the label to the input and announces the error", () => {
		const html = renderToStaticMarkup(
			<TextField id="token" name="token" label="用量令牌" error="这个值不对" />,
		);
		expect(html).toContain('for="token"');
		expect(html).toContain('id="token"');
		expect(html).toContain('aria-invalid="true"');
		expect(html).toContain("minds-shake");
		expect(html).toContain("这个值不对");
	});
});
