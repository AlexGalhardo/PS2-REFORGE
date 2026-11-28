// Adapted from stuarty/site (MIT, same author).
import config from "../../site.config.json";

/** The site is served from `origin + base`: a GitHub Pages project site lives under the base path of site.config.json. */
const base = import.meta.env.BASE_URL.replace(/\/$/, "");

export const site = {
	name: "PS2-REFORGE",
	description:
		"Rebuild a PlayStation 2 disc image you own as a native program on your own PC. Open source, local and private. Not playable yet.",
	origin: import.meta.env.SITE as string,
	base,
	repo: config.repo,
	editBase: `${config.repo}/edit/main/site/content`,
} as const;

/** Prefixes an internal path (`/docs/...`, `/brand/logo.svg`) with the base path; anything else is returned as is. */
export function withBase(href: string): string {
	if (!href.startsWith("/") || href.startsWith("//") || base === "") return href;
	return `${base}${href}`;
}
