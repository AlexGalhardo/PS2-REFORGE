// Tests of the changelog parser (site/src/lib/changelog.ts) and of the real CHANGELOG.md.
// Run with `bun run check:changelog`; exits 1 on the first group of failures.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ChangelogError, isCalendarDate, parseChangelog, parseInline, readChangelog, type Inline, type Release } from "../src/lib/changelog";

let failed = 0;
function test(name: string, fn: () => void): void {
	try {
		fn();
		console.log(`ok   ${name}`);
	} catch (error) {
		failed += 1;
		console.error(`FAIL ${name}\n     ${error instanceof Error ? error.message : String(error)}`);
	}
}

function text(nodes: Inline[]): string {
	return nodes
		.map((n) => (n.kind === "text" || n.kind === "code" ? n.text : text(n.children)))
		.join("");
}
function links(nodes: Inline[]): Inline[] {
	return nodes.flatMap((n) => (n.kind === "link" ? [n] : n.kind === "strong" ? links(n.children) : []));
}
function throwsChangelog(source: string, part: string): void {
	assert.throws(
		() => parseChangelog(source),
		(error: unknown) => error instanceof ChangelogError && error.message.includes(part),
		`expected a ChangelogError mentioning "${part}"`,
	);
}

const SAMPLE = `# Changelog

Intro paragraph with [a link](https://keepachangelog.com/).

## [Unreleased]

## [0.2.0] - 2026-11-28

### Added

- **core:** Add a thing ([abcdef1](https://github.com/AlexGalhardo/PS2-REFORGE/commit/abcdef1234567890abcdef1234567890abcdef12))
- A bullet without a scope that
  continues on a second line ([1234567](https://github.com/AlexGalhardo/ps2-reforge/commit/1234567890abcdef1234567890abcdef12345678))
- **site:** Move the site ([fedcba9](https://github.com/AlexGalhardo/reforgeon/commit/fedcba9876543210fedcba9876543210fedcba98))

### Fixed

- **cli:** Fix \`code\` and a <b>tag</b> ([0000000](https://github.com/AlexGalhardo/ps2-reforge/commit/0000000000000000000000000000000000000000))

## [0.1.0] - 2026-11-27

### Added

- **x:** First ([aaaaaaa](https://github.com/AlexGalhardo/ps2-reforge/commit/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa))

[Unreleased]: https://github.com/AlexGalhardo/PS2-REFORGE/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/AlexGalhardo/PS2-REFORGE/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/AlexGalhardo/ps2-reforge/releases/tag/v0.1.0
`;

test("versions and dates come out in file order, the empty Unreleased is not listed", () => {
	const r = parseChangelog(SAMPLE);
	assert.deepEqual(r.map((x) => x.version), ["0.2.0", "0.1.0"]);
	assert.deepEqual(r.map((x) => x.date), ["2026-11-28", "2026-11-27"]);
});

test("every bullet is kept, a continuation line joins its bullet", () => {
	const r = parseChangelog(SAMPLE);
	assert.deepEqual(r[0].groups.map((g) => [g.title, g.items.length]), [["Added", 3], ["Fixed", 1]]);
	assert.match(text(r[0].groups[0].items[1]), /^A bullet without a scope that continues on a second line/);
});

test("link definitions become the release links and never appear as text", () => {
	const r = parseChangelog(SAMPLE);
	assert.equal(r[0].url, "https://github.com/AlexGalhardo/PS2-REFORGE/compare/v0.1.0...v0.2.0");
	assert.equal(r[1].url, "https://github.com/AlexGalhardo/ps2-reforge/releases/tag/v0.1.0");
	for (const rel of r) for (const g of rel.groups) for (const item of g.items) assert.doesNotMatch(text(item), /\]:|compare\//);
});

test("every repository name gives commit links: both old spellings and the new one", () => {
	const r = parseChangelog(SAMPLE);
	const hosts = r[0].groups.flatMap((g) => g.items.flatMap((i) => links(i))).map((l) => (l.kind === "link" ? l.href : ""));
	assert.ok(hosts.some((h) => h.includes("/PS2-REFORGE/commit/")));
	assert.ok(hosts.some((h) => h.includes("/ps2-reforge/commit/")));
	assert.ok(hosts.some((h) => h.includes("/reforgeon/commit/")));
	assert.ok(links(r[0].groups[0].items[0]).every((l) => l.kind === "link" && l.commit));
});

test("a non-empty Unreleased section is listed first", () => {
	const r = parseChangelog(SAMPLE.replace("## [Unreleased]\n", "## [Unreleased]\n\n### Added\n\n- **a:** New one\n"));
	assert.equal(r[0].version, "Unreleased");
	assert.equal(r[0].date, null);
	assert.equal(r.length, 3);
});

test("raw HTML stays literal text and only https links survive", () => {
	const nodes = parseInline("<script>alert(1)</script> [a](javascript:alert(1)) [b](http://example.com) [c](https://example.com/x)");
	assert.equal(nodes.every((n) => n.kind !== "link" || n.href.startsWith("https://")), true);
	assert.equal(links(nodes).length, 1);
	assert.match(text(nodes), /<script>alert\(1\)<\/script> a b c/);
});

test("bold, code and escapes", () => {
	const nodes = parseInline("**core:** use `x < y` and \\*not bold\\*");
	assert.equal(nodes[0].kind, "strong");
	assert.ok(nodes.some((n) => n.kind === "code" && n.text === "x < y"));
	assert.match(text(nodes), /\*not bold\*/);
});

test("failure: empty file, wrong title, no release", () => {
	throwsChangelog("", "empty");
	throwsChangelog("\n\n", "empty");
	throwsChangelog("# Changes\n", "# Changelog");
	throwsChangelog("# Changelog\n\nOnly an intro.\n", "no release section");
	throwsChangelog("# Changelog\n\n## [Unreleased]\n", "no release section");
});

test("failure: malformed headings, versions and dates", () => {
	throwsChangelog("# Changelog\n\n## [0.1.0]\n", "release heading");
	throwsChangelog("# Changelog\n\n## [v1] - 2026-01-01\n", "not a version");
	throwsChangelog("# Changelog\n\n## [0.1.0] - 2026-13-45\n\n### Added\n\n- x\n", "invalid date");
	throwsChangelog(SAMPLE.replace("[0.1.0] - 2026-11-27", "[0.3.0] - 2026-11-27"), "not older");
	throwsChangelog(SAMPLE.replace("[0.1.0] - 2026-11-27", "[0.2.0] - 2026-11-27"), "duplicate");
	throwsChangelog(SAMPLE.replace("[0.1.0] - 2026-11-27", "[0.1.0] - 2026-12-01"), "dated after");
});

test("failure: an impossible calendar date is rejected, not rolled over", () => {
	for (const date of ["2026-02-31", "2026-02-30", "2026-04-31", "2025-02-29", "0000-00-00"]) {
		throwsChangelog(`# Changelog\n\n## [0.1.0] - ${date}\n\n### Added\n\n- x\n`, "invalid date");
	}
	assert.equal(isCalendarDate("2028-02-29"), true);
});

test("failure: input that would be lost silently is rejected", () => {
	const head = "# Changelog\n\n## [0.1.0] - 2026-01-01\n\n### Added\n\n- x\n";
	// A mistyped release heading in the intro or inside a release.
	throwsChangelog("# Changelog\n\n##[0.2.0] - 2026-02-01\n\n### Added\n\n- lost\n\n" + head.split("\n\n").slice(1).join("\n\n"), "before the first release");
	throwsChangelog(head + "\n##[0.0.9] - 2025-12-01\n", "unexpected line");
	// Malformed, duplicate and non-https link definitions.
	throwsChangelog(head + "\n[0.1.0]: https://example.com/a b\n", "unexpected line");
	throwsChangelog(head + "\n[0.1.0]: https://example.com/a\n[0.1.0]: https://example.com/b\n", "second link definition");
	throwsChangelog(head + "\n[0.1.0]: http://example.com/a\n", "not an https");
	throwsChangelog(head + "\n[0.1.0]: javascript:alert(1)\n", "not an https");
	// Nested bullets and empty bullets.
	throwsChangelog(head + "  - nested\n", "nested");
	throwsChangelog(head.replace("- x", "- "), "empty bullet");
	assert.equal(parseChangelog(head).length, 1);
});

test("pre-releases of one version are ordered", () => {
	const doc = (a: string, b: string): string =>
		`# Changelog\n\n## [${a}] - 2026-02-01\n\n### Added\n\n- x\n\n## [${b}] - 2026-01-01\n\n### Added\n\n- y\n`;
	assert.deepEqual(parseChangelog(doc("1.0.0-rc.2", "1.0.0-rc.1")).map((r) => r.version), ["1.0.0-rc.2", "1.0.0-rc.1"]);
	assert.deepEqual(parseChangelog(doc("1.0.0", "1.0.0-rc.10")).map((r) => r.version), ["1.0.0", "1.0.0-rc.10"]);
	throwsChangelog(doc("1.0.0-rc.1", "1.0.0-rc.2"), "not older");
});

test("a link with an empty label shows its address, not an empty anchor", () => {
	const nodes = parseInline("[](https://example.com/x)");
	assert.equal(text(nodes), "https://example.com/x");
});

test("failure: structure out of place and empty releases", () => {
	throwsChangelog("# Changelog\n\n### Added\n", "outside a release");
	throwsChangelog("# Changelog\n\n## [0.1.0] - 2026-01-01\n\n- loose bullet\n", "outside a group");
	throwsChangelog("# Changelog\n\n## [0.1.0] - 2026-01-01\n\n### Added\n\nA stray paragraph.\n", "unexpected line");
	throwsChangelog("# Changelog\n\n## [0.1.0] - 2026-01-01\n\n### Added\n", "no entries");
});

test("failure: a missing file fails with a clear message", () => {
	const here = process.cwd();
	process.chdir(mkdtempSync(join(tmpdir(), "changelog-")));
	try {
		assert.throws(() => readChangelog(), (error: unknown) => error instanceof ChangelogError && error.message.includes("cannot read"));
	} finally {
		process.chdir(here);
	}
});

test("the repository CHANGELOG.md: every version, date and bullet is kept", () => {
	const raw = readFileSync(join(process.cwd(), "..", "CHANGELOG.md"), "utf8").replace(/\r\n/g, "\n");
	const releases: Release[] = readChangelog();
	const headings = [...raw.matchAll(/^## \[(\d[^\]]*)\] - (\d{4}-\d{2}-\d{2})$/gm)].map((m) => [m[1], m[2]]);
	assert.deepEqual(releases.filter((r) => r.version !== "Unreleased").map((r) => [r.version, r.date]), headings);
	const bullets = raw.split("\n").filter((l) => l.startsWith("- ")).length;
	const kept = releases.reduce((n, r) => n + r.groups.reduce((m, g) => m + g.items.length, 0), 0);
	assert.equal(kept, bullets);
	for (const r of releases) assert.ok(r.url, `release ${r.version} has a link definition`);
});

if (failed > 0) {
	console.error(`${failed} failed`);
	process.exit(1);
}
console.log("check:changelog ok");
