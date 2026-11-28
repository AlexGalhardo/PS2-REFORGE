import { fileURLToPath } from "node:url";
import react from "@astrojs/react";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

// GitHub Pages project site: https://alexgalhardo.github.io/ps2-reforge/
// Links between Markdown pages are relative (`../faq/`), so they do not depend on the base path.
export default defineConfig({
	site: "https://alexgalhardo.github.io",
	base: "/ps2-reforge",
	output: "static",
	outDir: "dist",
	trailingSlash: "always",
	build: { format: "directory" },
	markdown: {
		shikiConfig: { themes: { light: "github-light", dark: "github-dark" }, defaultColor: false },
	},
	integrations: [react()],
	vite: {
		plugins: [tailwindcss()],
		resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
	},
});
