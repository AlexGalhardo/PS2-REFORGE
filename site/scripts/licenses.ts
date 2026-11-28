// Third-party licence texts for everything the site ships (build step, no dependency).
//
// What ships is read from the build itself, not from package.json: a Vite plugin records the node_modules
// modules inside every emitted chunk and the source files of every emitted asset (fonts, CSS), and after the
// build the files that really sit in dist/ are matched against that record. For each package found, the licence
// files are read from the installed package (the install is pinned by bun.lock, which is checked) and written,
// unchanged, to dist/licenses/third-party-licenses.txt. A package without a licence text fails the build:
// no text is ever written from memory.
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import type { AstroIntegration } from "astro";

export const LICENSES_FILE = "licenses/third-party-licenses.txt";

/** A package that ships in dist/, with the output files that carry it. */
export type ShippedPackage = { name: string; version: string; dir: string; licence: string; files: Set<string> };

export class LicenceError extends Error {
	constructor(message: string) {
		super(`third-party licences: ${message}`);
		this.name = "LicenceError";
	}
}

// The build runs from the site/ folder (the changelog parser relies on the same working directory).
const SITE_ROOT = process.cwd();
const LICENCE_FILE = /^(licen[cs]e|copying|notice|copyright)([-_. ].*)?$/i;

type BundleItem = {
	type: "chunk" | "asset";
	fileName: string;
	modules?: Record<string, { renderedLength: number }>;
	originalFileNames?: string[];
};

/** `/a/node_modules/.bun/x@1/node_modules/@scope/pkg/dist/f.js` gives the directory of `@scope/pkg`. */
export function packageDirOf(file: string): string | null {
	const clean = file.split("?")[0].split(sep).join("/");
	const at = clean.lastIndexOf("/node_modules/");
	if (at === -1) return null;
	const rest = clean.slice(at + "/node_modules/".length).split("/");
	const len = rest[0].startsWith("@") ? 2 : 1;
	if (rest.length < len) return null;
	return clean.slice(0, at + "/node_modules/".length) + rest.slice(0, len).join("/");
}

function readJson(path: string): Record<string, unknown> {
	return JSON.parse(readFileSync(path, "utf8")) as Record<string, unknown>;
}

/** The licence, copying and notice files at the root of a package, in a stable order. */
export function licenceFilesOf(dir: string): string[] {
	return readdirSync(dir)
		.filter((n) => LICENCE_FILE.test(n) && statSync(join(dir, n)).isFile())
		.sort();
}

function normalise(text: string): string {
	return text.replace(/\r\n/g, "\n").replace(/\s+$/, "") + "\n";
}

/**
 * Builds the text file. `packages` is what the build shipped. Throws a LicenceError listing every package that
 * is not in the lockfile or that has no licence text.
 */
export function renderLicences(packages: ShippedPackage[], lockText: string): string {
	const problems: string[] = [];
	const groups = new Map<string, { names: string[]; spdx: Set<string>; files: Set<string>; text: string }>();
	for (const pkg of [...packages].sort((a, b) => a.name.localeCompare(b.name))) {
		if (!lockText.includes(`"${pkg.name}@${pkg.version}"`)) {
			problems.push(`${pkg.name}@${pkg.version} is not in bun.lock`);
			continue;
		}
		const files = licenceFilesOf(pkg.dir);
		if (files.length === 0) {
			problems.push(`${pkg.name}@${pkg.version} ships no licence file (declared licence: ${pkg.licence || "none"})`);
			continue;
		}
		const text = files.map((f) => `[${f}]\n${normalise(readFileSync(join(pkg.dir, f), "utf8"))}`).join("\n");
		const entry = groups.get(text) ?? { names: [], spdx: new Set(), files: new Set(), text };
		entry.names.push(`${pkg.name} ${pkg.version}`);
		entry.spdx.add(pkg.licence || "not declared");
		for (const f of pkg.files) entry.files.add(f);
		groups.set(text, entry);
	}
	if (problems.length > 0) throw new LicenceError(problems.join("; "));

	const out = [
		"Third-party licences of the PS2-REFORGE website",
		"==============================================",
		"",
		"This file holds the licence and notice files of every third-party package whose code, font or style",
		"ships in this website, in the words of each package. The list is read from the files of the build, and",
		"the texts are copied from the installed packages at the versions pinned by the lockfile. Nothing here is",
		"retyped. Packages with the same text share one entry.",
		"",
	];
	let n = 0;
	for (const g of groups.values()) {
		n += 1;
		out.push("-".repeat(78), `${n}. ${g.names.join(", ")}`, `Declared licence: ${[...g.spdx].join(", ")}`);
		out.push(`Ships in: ${[...g.files].sort().slice(0, 6).join(", ")}${g.files.size > 6 ? ", ..." : ""}`, "");
		out.push(g.text);
	}
	return out.join("\n");
}

/** Reads the packages from the recorded build data and from the files in dist/. */
export function shippedPackages(chunks: Map<string, BundleItem>, distDir: string): ShippedPackage[] {
	const found = new Map<string, ShippedPackage>();
	const add = (file: string, out: string): void => {
		const dir = packageDirOf(file);
		if (!dir || !existsSync(join(dir, "package.json"))) return;
		const meta = readJson(join(dir, "package.json"));
		const name = String(meta.name);
		const version = String(meta.version);
		const key = `${name}@${version}`;
		const licence = typeof meta.license === "string" ? meta.license : "";
		const entry = found.get(key) ?? { name, version, dir, licence, files: new Set<string>() };
		entry.files.add(out);
		found.set(key, entry);
	};
	const addNamed = (name: string, out: string): void => add(join(SITE_ROOT, "node_modules", name, "package.json"), out);
	for (const path of walk(distDir)) {
		const out = relative(distDir, path).split(sep).join("/");
		const item = chunks.get(out);
		if (item?.type === "chunk") {
			for (const [id, info] of Object.entries(item.modules ?? {})) if (info.renderedLength > 0 || id.endsWith(".css")) add(id, out);
		} else if (item?.type === "asset") {
			for (const src of item.originalFileNames ?? []) add(join(SITE_ROOT, src), out);
		}
		// Output that carries a package without going through a module: the minified CSS of Tailwind (its
		// own `--tw-` variables and preflight), the island runtime of Astro inlined into pages, the colours of
		// the Shiki themes inlined into code blocks, and Lucide icons inlined as SVG.
		if (out.endsWith(".css") && /--tw-|tailwindcss/.test(readFileSync(path, "utf8"))) addNamed("tailwindcss", out);
		if (out.endsWith(".html")) {
			const html = readFileSync(path, "utf8");
			if (html.includes("<astro-island")) addNamed("astro", out);
			if (html.includes('class="astro-code')) addNamed("@shikijs/themes", out);
			// Icons drawn as static SVG at build time carry Lucide's class even when no script imports it.
			if (/class="lucide[ "]/.test(html)) addNamed("lucide-react", out);
		}
	}
	return [...found.values()];
}

function walk(dir: string): string[] {
	return readdirSync(dir).flatMap((n) => {
		const p = join(dir, n);
		return statSync(p).isDirectory() ? walk(p) : [p];
	});
}

export function licencesIntegration(): AstroIntegration {
	const chunks = new Map<string, BundleItem>();
	return {
		name: "ps2-reforge-licences",
		hooks: {
			"astro:config:setup": ({ updateConfig }) => {
				updateConfig({
					vite: {
						plugins: [
							{
								name: "ps2-reforge-record-shipped-modules",
								apply: "build",
								generateBundle(_options: unknown, bundle: Record<string, BundleItem>) {
									for (const [name, item] of Object.entries(bundle)) chunks.set(name, item);
								},
							},
						],
					},
				});
			},
			"astro:build:done": ({ dir }) => {
				const distDir = fileURLToPath(dir);
				const packages = shippedPackages(chunks, distDir);
				if (packages.length === 0) throw new LicenceError("the build shipped no third-party package; the recording is broken");
				const lock = readFileSync(join(SITE_ROOT, "bun.lock"), "utf8");
				const text = renderLicences(packages, lock);
				const target = join(distDir, LICENSES_FILE);
				mkdirSync(dirname(target), { recursive: true });
				writeFileSync(target, text);
				writeFileSync(
					join(distDir, "licenses", "shipped-packages.json"),
					JSON.stringify(
						packages.map((p) => ({ name: p.name, version: p.version, licence: p.licence })).sort((a, b) => a.name.localeCompare(b.name)),
						null,
						"\t",
					) + "\n",
				);
				console.log(`licences: ${packages.length} packages, ${text.length} bytes -> ${LICENSES_FILE}`);
			},
		},
	};
}
