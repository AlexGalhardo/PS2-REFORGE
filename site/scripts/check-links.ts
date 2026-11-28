// Checks that every internal link and #fragment of the built site resolves.
import { existsSync } from "node:fs";
import { BASE, DIST, pages, references } from "./html";

const all = pages();
const byUrl = new Map(all.map((p) => [p.url, p]));
const failures: string[] = [];

for (const page of all) {
	for (const ref of references(page.html)) {
		if (/^[a-z][a-z0-9+.-]*:/i.test(ref) || ref.startsWith("//")) continue;
		const target = new URL(ref, `https://x${page.url}`);
		if (target.pathname !== page.url || ref.startsWith("#") === false) {
			const path = target.pathname;
			const isFile = /\.[a-z0-9]+$/i.test(path);
			if (isFile) {
				const asset = path.slice(BASE.length);
				const known = ["/search-index.json", "/sitemap.xml", "/robots.txt"];
				if (!known.includes(asset) && !byUrl.has(path) && !existsSync(`${DIST}${asset}`)) {
					failures.push(`${page.url}: missing file ${path}`);
				}
				continue;
			}
			if (!byUrl.has(path)) {
				failures.push(`${page.url}: broken link ${ref}`);
				continue;
			}
		}
		if (target.hash.length > 1) {
			const dest = byUrl.get(target.pathname);
			const id = decodeURIComponent(target.hash.slice(1));
			if (dest && !dest.html.includes(`id="${id}"`)) failures.push(`${page.url}: missing anchor ${ref}`);
		}
	}
}

if (failures.length > 0) {
	console.error([...new Set(failures)].join("\n"));
	process.exit(1);
}
console.log(`check:links ok, ${all.length} pages`);
