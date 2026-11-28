// Checks the third-party licence output of the site build (run after `bun run build`).
//   1. Self tests of the generator: a package without a licence text, or one that is not in the lockfile, fails.
//   2. The generated file exists and names every shipped package.
//   3. Independent evidence in dist/ (signatures that only a package leaves) is covered by the file.
//   4. The legal page links to the file.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, sep } from "node:path";
import { LICENSES_FILE, LicenceError, renderLicences, type ShippedPackage } from "./licenses";
import { DIST } from "./html";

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

function fakePackage(root: string, name: string, files: Record<string, string>): ShippedPackage {
	const dir = join(root, "node_modules", ...name.split("/"));
	mkdirSync(dir, { recursive: true });
	writeFileSync(join(dir, "package.json"), JSON.stringify({ name, version: "1.0.0", license: "MIT" }));
	for (const [file, text] of Object.entries(files)) writeFileSync(join(dir, file), text);
	return { name, version: "1.0.0", dir, licence: "MIT", files: new Set(["_astro/a.js"]) };
}

const root = mkdtempSync(join(tmpdir(), "licences-"));
const lock = (names: string[]): string => names.map((n) => `"${n}@1.0.0"`).join("\n");

test("generator: a licence text is copied unchanged and equal texts share one entry", () => {
	const a = fakePackage(root, "pkg-a", { LICENSE: "MIT License\r\nCopyright (c) A\r\n" });
	const b = fakePackage(root, "pkg-b", { LICENSE: "MIT License\nCopyright (c) A\n" });
	const out = renderLicences([a, b], lock(["pkg-a", "pkg-b"]));
	assert.match(out, /1\. pkg-a 1\.0\.0, pkg-b 1\.0\.0/);
	assert.match(out, /MIT License\nCopyright \(c\) A\n/);
	assert.equal(out.includes("\r"), false);
});

test("generator: a package with no licence file fails the build", () => {
	const none = fakePackage(root, "pkg-none", { "README.md": "no licence here" });
	assert.throws(
		() => renderLicences([none], lock(["pkg-none"])),
		(e: unknown) => e instanceof LicenceError && e.message.includes("pkg-none@1.0.0 ships no licence file"),
	);
});

test("generator: a package that is not in the lockfile fails the build", () => {
	const p = fakePackage(root, "pkg-unlocked", { LICENSE: "MIT" });
	assert.throws(() => renderLicences([p], lock([])), (e: unknown) => e instanceof LicenceError && e.message.includes("not in bun.lock"));
});

function walk(dir: string): string[] {
	return readdirSync(dir).flatMap((n) => {
		const p = join(dir, n);
		return statSync(p).isDirectory() ? walk(p) : [p];
	});
}

if (!existsSync(DIST)) {
	console.error("site/dist does not exist: run `bun run build` first");
	process.exit(1);
}

const file = join(DIST, LICENSES_FILE);
const manifestFile = join(DIST, "licenses", "shipped-packages.json");
test("output: the licence file and the package list exist", () => {
	assert.ok(existsSync(file), `${LICENSES_FILE} is missing from dist/`);
	assert.ok(existsSync(manifestFile), "licenses/shipped-packages.json is missing from dist/");
});

if (existsSync(file) && existsSync(manifestFile)) {
	const text = readFileSync(file, "utf8");
	const shipped = JSON.parse(readFileSync(manifestFile, "utf8")) as { name: string; version: string }[];
	const dist = walk(DIST).map((p) => ({ out: relative(DIST, p).split(sep).join("/"), path: p }));

	test("output: every shipped package is named in the file with its licence text", () => {
		assert.ok(shipped.length > 0, "no package recorded");
		for (const p of shipped) assert.ok(text.includes(`${p.name} ${p.version}`), `${p.name} ${p.version} is not in the file`);
		assert.doesNotMatch(text, /Declared licence: .*\n.*\n\n\n/, "an entry has no text");
	});

	// Signatures that only a package leaves in the output, found without using the build record.
	const signatures: { find: RegExp; ext: RegExp; pkg: string }[] = [
		{ find: /react\.dev\/errors/, ext: /\.js$/, pkg: "react-dom" },
		{ find: /base-ui\.com\/production-error/, ext: /\.js$/, pkg: "@base-ui/react" },
		{ find: /lucide/i, ext: /\.js$/, pkg: "lucide-react" },
		{ find: /^@font-face\{font-family:Inter/, ext: /\.css$/, pkg: "@fontsource/inter" },
		{ find: /--tw-/, ext: /\.css$/, pkg: "tailwindcss" },
		{ find: /<astro-island/, ext: /\.html$/, pkg: "astro" },
		{ find: /class="astro-code/, ext: /\.html$/, pkg: "@shikijs/themes" },
		{ find: /class="lucide[ "]/, ext: /\.html$/, pkg: "lucide-react" },
	];
	test("dist: every package that leaves a signature in the output is covered", () => {
		const names = new Set(shipped.map((p) => p.name));
		for (const s of signatures) {
			const hit = dist.find((f) => s.ext.test(f.out) && s.find.test(readFileSync(f.path, "utf8")));
			if (hit) assert.ok(names.has(s.pkg), `${s.pkg} leaves a signature in ${hit.out} but is not in the licence file`);
		}
	});

	test("dist: every font file belongs to a covered font package", () => {
		const fonts = dist.filter((f) => /\.(woff2?|ttf|otf)$/.test(f.out));
		assert.ok(fonts.length > 0, "no font in dist/ (the check would be empty)");
		for (const f of fonts) {
			assert.match(f.out, /inter-/, `${f.out} is not an Inter file; add its licence`);
			assert.ok(shipped.some((p) => p.name === "@fontsource/inter"), "Inter files ship but @fontsource/inter is not covered");
		}
		assert.match(text, /SIL OPEN FONT LICENSE/i);
	});

	test("dist: the legal page links to the licence file", () => {
		const page = readFileSync(join(DIST, "docs", "legal", "index.html"), "utf8");
		assert.ok(page.includes("licenses/third-party-licenses.txt"), "no link on the legal page");
	});
}

if (failed > 0) {
	console.error(`${failed} failed`);
	process.exit(1);
}
console.log("check:licenses ok");
