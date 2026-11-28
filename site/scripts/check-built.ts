// Checks the built site: base path on every internal reference, no third-party host, no tracking words.
import { BASE, DIST, pages, references } from "./html";
import config from "../site.config.json";
import { existsSync } from "node:fs";

const ALLOWED_HOSTS = new Set(["github.com", new URL(config.origin).hostname, "rustup.rs"]);
const failures: string[] = [];

if (!existsSync(DIST)) {
	console.error("site/dist does not exist: run `bun run build` first");
	process.exit(1);
}

const all = pages();
for (const page of all) {
	if (!/<title>[^<]+<\/title>/.test(page.html)) failures.push(`${page.file}: no <title>`);
	if (!/<h1[\s>]/.test(page.html)) failures.push(`${page.file}: no <h1>`);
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
