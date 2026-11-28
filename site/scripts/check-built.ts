// Checks the built site: the right base path on every address, no third-party host, no tracking words.
import { existsSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import config from "../site.config.json";
import { addressProblems, canonicalProblems, configProblems, indexProblems } from "./base-check";
import { BASE, DIST, pages, references, walk } from "./html";

const ALLOWED_HOSTS = new Set(["github.com", new URL(config.origin).hostname, "rustup.rs"]);
const failures: string[] = [];

if (!existsSync(DIST)) {
	console.error("site/dist does not exist: run `bun run build` first");
	process.exit(1);
}

failures.push(...configProblems(config, process.env.GITHUB_REPOSITORY));
for (const file of walk(DIST).filter((f) => /\.(html|css|js|xml|json|txt)$/.test(f))) {
	failures.push(...addressProblems(relative(DIST, file), readFileSync(file, "utf8"), config));
}

const all = pages();
const built = (name: string): string => readFileSync(join(DIST, name), "utf8");
const indexable = all.filter((p) => !/<meta name="robots" content="noindex"/.test(p.html)).map((p) => p.url);
failures.push(...indexProblems(built("sitemap.xml"), built("robots.txt"), built("search-index.json"), indexable, config));
for (const page of all) {
	if (!/<title>[^<]+<\/title>/.test(page.html)) failures.push(`${page.file}: no <title>`);
	if (!/<h1[\s>]/.test(page.html)) failures.push(`${page.file}: no <h1>`);
	failures.push(...canonicalProblems(page.file, page.url, page.html, config.origin));
	for (const ref of references(page.html)) {
		if (ref.startsWith("//")) failures.push(`${page.file}: protocol-relative reference ${ref}`);
		else if (ref.startsWith("/") && !ref.startsWith(`${BASE}/`)) failures.push(`${page.file}: ${ref} lacks ${BASE}`);
		else if (/^https?:\/\//.test(ref)) {
			const host = new URL(ref).hostname;
			if (!ALLOWED_HOSTS.has(host)) failures.push(`${page.file}: external host ${host}`);
		}
	}
	if (/googletagmanager|google-analytics|gtag\(|plausible|matomo|hotjar/i.test(page.html)) {
		failures.push(`${page.file}: analytics reference`);
	}
}

if (failures.length > 0) {
	console.error(failures.join("\n"));
	process.exit(1);
}
console.log(`check:built ok, ${all.length} pages`);
