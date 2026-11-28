import { fileURLToPath } from "node:url";
import react from "@astrojs/react";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";
import config from "./site.config.json" with { type: "json" };
import { licencesIntegration } from "./scripts/licenses.ts";

// GitHub Pages project site. The address lives in site.config.json (one place to change the base path).
// Links between Markdown pages are relative (`../faq/`), so they do not depend on the base path.
export default defineConfig({
	site: config.origin,
	base: config.base,
	output: "static",
	outDir: "dist",
	trailingSlash: "always",
	build: { format: "directory" },
	markdown: {
		shikiConfig: { themes: { light: "github-light", dark: "github-dark" }, defaultColor: false },
	},
	integrations: [react(), licencesIntegration()],
	vite: {
		plugins: [tailwindcss()],
		resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
	},
});
