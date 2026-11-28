// Parses the repository CHANGELOG.md (Keep a Changelog layout, written by the release tool) at build time.
// The file is the single source: the site reads it and never keeps a copy. It is treated as untrusted text:
// the parser produces plain data, the page renders it as escaped text nodes, and only https links survive.
// The idea (render the repository changelog at build time) is adapted from stuarty/site (MIT, same author).
import { readFileSync } from "node:fs";
import { pathToFileURL, fileURLToPath } from "node:url";

/** Inline content of a bullet. Text is always rendered escaped; there is no raw HTML node. */
export type Inline =
	| { kind: "text"; text: string }
	| { kind: "strong"; children: Inline[] }
	| { kind: "code"; text: string }
	| { kind: "link"; href: string; commit: boolean; children: Inline[] };

export type Group = { title: string; items: Inline[][] };

export type Release = {
	/** `0.5.0`, or `Unreleased` when that section has entries. Also the anchor id. */
	version: string;
	date: string | null;
	/** The compare (or tag) link from the link definitions at the end of the file, https only. */
	url: string | null;
	groups: Group[];
};

export class ChangelogError extends Error {
	constructor(message: string) {
		super(`CHANGELOG.md: ${message}`);
		this.name = "ChangelogError";
	}
}

const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const RELEASE_HEADING = /^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})$/;
const DEFINITION = /^\[([^\]]+)\]:\s+(\S+)$/;
const COMMIT_PATH = /\/commit\/[0-9a-f]{7,40}$/;

function isHttps(href: string): boolean {
	try {
		return new URL(href).protocol === "https:";
	} catch {
		return false;
	}
}

/** `**bold**`, `` `code` `` and `[text](https://...)`; everything else, raw HTML included, stays literal text. */
export function parseInline(source: string): Inline[] {
	const out: Inline[] = [];
	let text = "";
	const flush = (): void => {
		if (text) out.push({ kind: "text", text });
		text = "";
	};
	let i = 0;
	while (i < source.length) {
		const rest = source.slice(i);
		if (rest.startsWith("\\") && rest.length > 1 && /[\\`*[\]()<>_#.!-]/.test(rest[1])) {
			text += rest[1];
			i += 2;
		} else if (rest.startsWith("**")) {
			const end = rest.indexOf("**", 2);
			if (end > 2) {
				flush();
				out.push({ kind: "strong", children: parseInline(rest.slice(2, end)) });
				i += end + 2;
			} else {
				text += "**";
				i += 2;
			}
		} else if (rest.startsWith("`")) {
			const end = rest.indexOf("`", 1);
			if (end > 1) {
				flush();
				out.push({ kind: "code", text: rest.slice(1, end) });
				i += end + 1;
			} else {
				text += "`";
				i += 1;
			}
		} else if (rest.startsWith("[")) {
			const m = /^\[([^\]]*)\]\(((?:[^()\s]|\([^()\s]*\))*)\)/.exec(rest);
			if (m) {
				flush();
				const parsed = parseInline(m[1]);
				// An empty label would give an anchor with no name: show the address instead.
				const children: Inline[] = parsed.length > 0 ? parsed : [{ kind: "text", text: m[2] }];
				// A link that is not https is dropped and its label kept as text.
				if (isHttps(m[2])) out.push({ kind: "link", href: m[2], commit: COMMIT_PATH.test(new URL(m[2]).pathname), children });
				else out.push(...children);
				i += m[0].length;
			} else {
				text += "[";
				i += 1;
			}
		} else {
			text += rest[0];
			i += 1;
		}
	}
	flush();
	return out;
}

function compareVersions(a: string, b: string): number {
	const pa = a.split("-")[0].split(".").map(Number);
	const pb = b.split("-")[0].split(".").map(Number);
	for (let k = 0; k < 3; k++) if (pa[k] !== pb[k]) return pa[k] - pb[k];
	// A pre-release sorts before its release; two pre-releases compare identifier by identifier (SemVer 11).
	const ra = a.includes("-") ? a.slice(a.indexOf("-") + 1).split(".") : null;
	const rb = b.includes("-") ? b.slice(b.indexOf("-") + 1).split(".") : null;
	if (!ra || !rb) return (ra ? 0 : 1) - (rb ? 0 : 1);
	for (let k = 0; k < Math.max(ra.length, rb.length); k++) {
		if (ra[k] === undefined) return -1;
		if (rb[k] === undefined) return 1;
		const na = /^\d+$/.test(ra[k]);
		const nb = /^\d+$/.test(rb[k]);
		if (na && nb && Number(ra[k]) !== Number(rb[k])) return Number(ra[k]) - Number(rb[k]);
		if (na !== nb) return na ? -1 : 1;
		if (!na && ra[k] !== rb[k]) return ra[k] < rb[k] ? -1 : 1;
	}
	return 0;
}

/** True for a real calendar date written as YYYY-MM-DD (2026-02-31 is not one; Date.parse would roll it over). */
export function isCalendarDate(value: string): boolean {
	const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
	if (!m) return false;
	const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
	const date = new Date(Date.UTC(y, mo - 1, d));
	return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d;
}

/**
 * Parses the changelog text. Fails loudly on anything that is not the expected layout: a changelog that parses
 * to nothing must never publish an empty page. Release order must be newest first (versions descending, dates
 * not increasing); an empty `[Unreleased]` section is not listed.
 */
export function parseChangelog(raw: string): Release[] {
	const lines = raw.replace(/\r\n/g, "\n").split("\n");
	if (lines.every((l) => l.trim() === "")) throw new ChangelogError("the file is empty");
	if (lines[0] !== "# Changelog") throw new ChangelogError('the first line must be "# Changelog"');

	const definitions = new Map<string, string>();
	const releases: Release[] = [];
	let current: Release | null = null;
	let group: Group | null = null;
	let lastBullet: string[] | null = null;
	let unreleased: Release | null = null;
	let seenFirstRelease = false;

	const closeBullet = (): void => {
		if (lastBullet && group) group.items.push(parseInline(lastBullet.join(" ")));
		lastBullet = null;
	};

	for (let n = 1; n < lines.length; n++) {
		const line = lines[n];
		const where = `line ${n + 1}`;
		const def = DEFINITION.exec(line);
		if (def) {
			closeBullet();
			if (definitions.has(def[1])) throw new ChangelogError(`${where}: a second link definition for [${def[1]}]`);
			if (!isHttps(def[2])) throw new ChangelogError(`${where}: the link definition for [${def[1]}] is not an https address`);
			definitions.set(def[1], def[2]);
			continue;
		}
		if (line.startsWith("## ")) {
			closeBullet();
			group = null;
			seenFirstRelease = true;
			if (line === "## [Unreleased]") {
				if (unreleased) throw new ChangelogError(`${where}: a second [Unreleased] section`);
				unreleased = { version: "Unreleased", date: null, url: null, groups: [] };
				current = unreleased;
				continue;
			}
			const m = RELEASE_HEADING.exec(line);
			if (!m) throw new ChangelogError(`${where}: release heading not in the form "## [x.y.z] - YYYY-MM-DD": ${line}`);
			if (!VERSION.test(m[1])) throw new ChangelogError(`${where}: not a version: ${m[1]}`);
			if (releases.some((r) => r.version === m[1])) throw new ChangelogError(`${where}: duplicate version ${m[1]}`);
			const previous = releases.at(-1);
			if (previous) {
				if (compareVersions(m[1], previous.version) >= 0) {
					throw new ChangelogError(`${where}: ${m[1]} is not older than ${previous.version}`);
				}
				if (previous.date && m[2] > previous.date) throw new ChangelogError(`${where}: ${m[1]} is dated after ${previous.version}`);
			}
			if (!isCalendarDate(m[2])) throw new ChangelogError(`${where}: invalid date ${m[2]}`);
			current = { version: m[1], date: m[2], url: null, groups: [] };
			releases.push(current);
			continue;
		}
		if (line.startsWith("### ")) {
			closeBullet();
			if (!current) throw new ChangelogError(`${where}: a group outside a release`);
			const title = line.slice(4).trim();
			if (!title) throw new ChangelogError(`${where}: empty group title`);
			group = { title, items: [] };
			current.groups.push(group);
			continue;
		}
		if (line.startsWith("- ")) {
			closeBullet();
			if (!group) throw new ChangelogError(`${where}: a bullet outside a group`);
			if (line.slice(2).trim() === "") throw new ChangelogError(`${where}: an empty bullet`);
			lastBullet = [line.slice(2).trim()];
			continue;
		}
		if (/^\s+[-*+] /.test(line)) throw new ChangelogError(`${where}: nested lists are not supported: ${line.trim().slice(0, 80)}`);
		if (/^\s{2,}\S/.test(line) && lastBullet) {
			lastBullet.push(line.trim());
			continue;
		}
		if (line.trim() === "") {
			closeBullet();
			continue;
		}
		// The intro paragraphs are not shown, but a mistyped heading or bullet there must not hide a release.
		if (!seenFirstRelease) {
			if (line.startsWith("#") || /^\s*[-*+] /.test(line) || line.startsWith("[")) {
				throw new ChangelogError(`${where}: unexpected line before the first release: ${line.slice(0, 80)}`);
			}
			continue;
		}
		throw new ChangelogError(`${where}: unexpected line: ${line.slice(0, 80)}`);
	}
	closeBullet();

	if (releases.length === 0) throw new ChangelogError("no release section found");
	for (const r of releases) {
		const url = definitions.get(r.version);
		r.url = url && isHttps(url) ? url : null;
		if (r.groups.every((g) => g.items.length === 0)) throw new ChangelogError(`release ${r.version} has no entries`);
	}
	const listed = unreleased && unreleased.groups.some((g) => g.items.length > 0) ? [unreleased, ...releases] : releases;
	if (unreleased) {
		const url = definitions.get("Unreleased");
		unreleased.url = url && isHttps(url) ? url : null;
	}
	return listed;
}

/** Reads `../CHANGELOG.md` (the repository root) relative to the site folder, which is the build working directory. */
export function readChangelog(): Release[] {
	const file = fileURLToPath(new URL("../CHANGELOG.md", pathToFileURL(`${process.cwd()}/`)));
	let raw: string;
	try {
		raw = readFileSync(file, "utf8");
	} catch (cause) {
		throw new ChangelogError(`cannot read ${file} (the site must be built from the site/ folder): ${String(cause)}`);
	}
	return parseChangelog(raw);
}
