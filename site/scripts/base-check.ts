// Finds a wrong base path in the built site. GitHub Pages serves a project site under the name of its repository and
// does not redirect an old name, so a wrong base breaks every image, style and link. The build and the checks read
// the same config, so the config is compared with something else first: the repository name, and the repository
// that GitHub Actions reports.

export type SiteConfig = { origin: string; base: string; repo: string };

/** Bases the site had before. No address may use them. Plain text may: the changelog tells the history. */
const FORMER_BASES = ["/PS2-REFORGE"];

/** `actionsRepository` is `GITHUB_REPOSITORY` (`owner/name`). It is undefined outside GitHub Actions. */
export function configProblems(config: SiteConfig, actionsRepository: string | undefined): string[] {
	const out: string[] = [];
	const [owner = "", name = ""] = new URL(config.repo).pathname.slice(1).split("/");
	if (config.base !== `/${name}`) out.push(`site.config.json: base ${config.base} is not the repository name /${name}`);
	if (new URL(config.origin).hostname !== `${owner.toLowerCase()}.github.io`) {
		out.push(`site.config.json: origin ${config.origin} is not the GitHub Pages host of ${owner}`);
	}
	// A fork may have another name and its own address, so only the owner's repository is compared.
	const [actionsOwner = "", actionsName = ""] = (actionsRepository ?? "").split("/");
	if (actionsOwner.toLowerCase() === owner.toLowerCase() && actionsName !== name) {
		out.push(`site.config.json: the repository is now ${actionsRepository}, not ${owner}/${name}`);
	}
	return out;
}

const escape = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Addresses with a wrong base in one text file of the build: HTML (with `srcset`), CSS, scripts, XML, JSON or text.
 * A script may hold a path without the base, and the origin alone, because `withBase` joins them when it runs.
 */
export function addressProblems(file: string, text: string, config: SiteConfig): string[] {
	const out = new Set<string>();
	const script = file.endsWith(".js");
	const add = (address: string, reason: string): void => {
		out.add(`${file}: ${address} ${reason}`);
	};
	// Full addresses on the site's own host.
	for (const [url] of text.matchAll(new RegExp(`${escape(config.origin)}[^\\s"'\`<>)\\\\]*`, "gi"))) {
		const path = url.slice(config.origin.length);
		if (script && path === "") continue;
		if (path !== config.base && !path.startsWith(`${config.base}/`)) add(url, `is not under ${config.base}`);
	}
	// Generated assets and brand images, wherever they are named: attributes, `srcset`, `url()` and scripts.
	for (const [, prefix = "", folder] of text.matchAll(/(?<=["'`(=,\s]|&quot;)((?:\/[\w.~-]+)?)\/(_astro|brand)\//g)) {
		if (script && prefix === "") continue;
		if (prefix !== config.base) add(`${prefix}/${folder}/`, `is not under ${config.base}`);
	}
	// Any address that starts with a former base. A quote or a bracket before it tells an address from plain text.
	for (const former of FORMER_BASES) {
		if (former === config.base) continue;
		for (const [, address = ""] of text.matchAll(new RegExp(`(?:["'\`(]|&quot;)(${escape(former)}(?![\\w-])[^\\s"'\`)&]*)`, "gi"))) {
			add(address, `uses the former base ${former}`);
		}
	}
	return [...out];
}

/** The canonical link of a page must be its own address. A page without one must ask not to be indexed. */
export function canonicalProblems(file: string, url: string, html: string, origin: string): string[] {
	const canonical = /<link rel="canonical" href="([^"]*)"/.exec(html)?.[1];
	if (canonical === undefined) return /<meta name="robots" content="noindex"/.test(html) ? [] : [`${file}: no canonical link`];
	return canonical === `${origin}${url}` ? [] : [`${file}: canonical is ${canonical}, expected ${origin}${url}`];
}

/** The sitemap must list exactly the pages that can be indexed, and robots.txt must point to it. */
export function indexProblems(sitemap: string, robots: string, searchIndex: string, indexable: readonly string[], config: SiteConfig): string[] {
	const out: string[] = [];
	const listed = [...sitemap.matchAll(/<loc>([^<]*)<\/loc>/g)].map((m) => m[1] ?? "").sort();
	const expected = indexable.map((url) => `${config.origin}${url}`).sort();
	for (const url of listed) if (!expected.includes(url)) out.push(`sitemap.xml: ${url} is not a page of the site`);
	for (const url of expected) if (!listed.includes(url)) out.push(`sitemap.xml: ${url} is missing`);
	const line = `Sitemap: ${config.origin}${config.base}/sitemap.xml`;
	if (!robots.split("\n").includes(line)) out.push(`robots.txt: expected "${line}"`);
	// The search dialog adds the base, so the index stores paths without it.
	const entries: unknown = JSON.parse(searchIndex);
	if (!Array.isArray(entries) || entries.length === 0) return [...out, "search-index.json: no entries"];
	for (const entry of entries as { href?: unknown }[]) {
		const path = typeof entry.href === "string" ? (entry.href.split("#")[0] ?? "") : "";
		if (!indexable.includes(`${config.base}${path.replace(/\/$/, "")}/`)) out.push(`search-index.json: ${String(entry.href)} is not a page of the site`);
	}
	return out;
}
