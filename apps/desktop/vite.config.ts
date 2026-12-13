import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
	plugins: [react(), tailwindcss()],
	build: {
		rolldownOptions: {
			treeshake: {
				// This file only forwards named exports. Let settings and workspace
				// commands travel with their views. Keep normal analysis for all leaves.
				moduleSideEffects: [
					{ test: /\/apps\/desktop\/src\/bridge\/index\.ts$/, sideEffects: false },
				],
			},
		},
	},
	server: {
		port: 5173,
		strictPort: true,
	},
	clearScreen: false,
	envPrefix: ["MINDS_"],
});
