import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

import config from "../site.config.json";

export const BASE = config.base;
export const DIST = fileURLToPath(new URL("../dist", import.meta.url));

export function walk(dir: string): string[] {
	return readdirSync(dir).flatMap((name: string) => {
		const path = join(dir, name);
		return statSync(path).isDirectory() ? walk(path) : [path];
	});
}

export type Page = { file: string; url: string; html: string };

/** Every built HTML page with the URL path it is served at (under the base). */
export function pages(): Page[] {
	return walk(DIST)
		.filter((f) => f.endsWith(".html"))
		.map((file) => {
			const rel = relative(DIST, file).split(sep).join("/");
			const url = rel === "404.html" ? `${BASE}/404.html` : `${BASE}/${rel.replace(/index\.html$/, "")}`;
			return { file: rel, url, html: readFileSync(file, "utf8") };
		});
}

/** The `href` and `src` values of a page (inline scripts and styles are not parsed). */
export function references(html: string): string[] {
	return [...html.matchAll(/\s(?:href|src)="([^"]*)"/g)].map((m) => m[1].replace(/&amp;/g, "&"));
}
