import { defineConfig } from "vitest/config";

export default defineConfig({
	test: {
		// `happy-dom` gives the form parser a real DOMParser without a browser.
		environment: "happy-dom",
		include: ["packages/*/src/**/*.test.{ts,tsx}", "apps/*/src/**/*.test.{ts,tsx}"],
	},
});
