import { fileURLToPath } from "node:url";
import react from "@astrojs/react";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

// GitHub Pages project site: https://alexgalhardo.github.io/ps2-reforge/
export default defineConfig({
	site: "https://alexgalhardo.github.io",
	base: "/ps2-reforge",
	output: "static",
	outDir: "dist",
	trailingSlash: "always",
	build: { format: "directory" },
	integrations: [react()],
	vite: {
		plugins: [tailwindcss()],
		resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
	},
});
