// The copy of the landing page. Every claim follows the code and docs/plans/00-roadmap.md:
// what has not shipped is listed only in `roadmap`.
import type { ImageMetadata } from "astro";
import libraryDark from "@/assets/launcher/library-dark.png";
import libraryLight from "@/assets/launcher/library-light.png";

/** The part of a capture to show: its left edge, top edge and width, in pixels of the 1280x800 original. */
export interface Crop {
	x: number;
	y: number;
	w: number;
}

export interface Screen {
	dark: ImageMetadata;
	light: ImageMetadata;
	alt: string;
	/** The square part shown on a phone, where the whole window would be too small to read. */
	phone: Crop;
}

/** The drawings of Sketch.astro. */
export type Art = "disc" | "folder" | "build";

export interface Step {
	id: string;
	title: string;
	text: string;
	/** Shown until `capture` is set. */
	sketch: { art: Art; label: string };
	/** A real capture of this step. It replaces the drawing. `crop` shows only the part the step is about. */
	capture?: { screen: Screen; crop?: Crop };
}

export const library: Screen = {
	dark: libraryDark,
	light: libraryLight,
	alt: "The launcher's library: sample games with a title and a serial on each card, a search box, an Add disc button, and filters in the sidebar.",
	phone: { x: 258, y: 8, w: 608 },
};

/**
 * The flow we want. The launcher does not work like this yet: it has no drag and drop and no output folder.
 * When it does, change all of `flow` and add a `capture` to each step.
 */
export const flow = {
	status: "Planned: not in the launcher yet",
	title: "Your disc, a folder, and Build",
	lead: "This is the simple path we are working towards. The launcher does not work this way yet, and no game is playable yet.",
	sketchNote: "Drawing, not a screenshot",
	steps: [
		{
			id: "disc",
			title: "Add your disc",
			text: "Drag in your game's .iso file, or click to choose it.",
			sketch: { art: "disc", label: "Drawing of a disc going into a tray" },
		},
		{
			id: "folder",
			title: "Choose a folder",
			text: "Pick where to save the finished program.",
			sketch: { art: "folder", label: "Drawing of a chip going into a folder" },
		},
		{
			id: "build",
			title: "Click Build",
			text: "That's it. Everything else is automatic.",
			sketch: { art: "build", label: "Drawing of a hammer striking hot metal on an anvil" },
		},
	] as readonly Step[],
} as const;

export const promises = [
	{
		icon: "disc",
		title: "Bring your own disc",
		text: "You make the image from a disc you own. The project never distributes games, BIOS files, firmware, keys or game assets.",
	},
	{
		icon: "drive",
		title: "Your image stays intact",
		text: "REFORGEON only reads your disc image. The rebuilt program is made on your machine and stays there.",
	},
	{
		icon: "eye-off",
		title: "No telemetry",
		text: "The network is used only when you start or enable it. On the command line, --offline turns it off.",
	},
] as const;

/** Real output formats (crates/reforgeon-cli/src/render/human.rs) with made-up serials and values. */
export const commands = [
	{
		id: "identify",
		label: "Identify",
		command: "reforgeon identify game.iso",
		output: [
			"Image      game.iso  (iso, 4.2 GiB)",
			"Game ID    SLUS-00001",
			"Region     NTSC-U",
			"Video      NTSC",
			"Boot file  SLUS_000.01  (4.0 MiB)",
			"Media      DVD",
		],
	},
	{
		id: "library",
		label: "Library",
		command: "reforgeon library add game.iso",
		output: ["Added      SLUS-00001  SLUS-00001  (iso)", "1 added, 0 updated, 0 skipped"],
	},
	{
		id: "analyze",
		label: "Analyse",
		command: "reforgeon analyze SLUS-00001",
		output: [
			"Game ID      SLUS-00001",
			"Executable   ELF32 little-endian MIPS, entry 0x00100008",
			"Segments     2 loadable (1 executable)",
			"Code words   950,272 swept; 1.3% not classified as instructions",
			"Call stubs   120 kernel-call stubs; 20 other syscall words",
			"IOP modules  3 (1 embedded, 2 as disc files)",
			"VU regions   3 candidates (heuristic)",
			"Written      games/SLUS-00001/analysis.json",
		],
	},
] as const;

export const commandNotes = [
	{ icon: "code", title: "Ready for scripts", text: "Add --json for a machine-readable result. Every exit code is documented." },
	{ icon: "library", title: "The whole flow", text: "Identify, analyse, build, run and report, one command at a time." },
	{ icon: "doctor", title: "Check your setup", text: "Run reforgeon doctor to find problems with your environment." },
] as const;

export const roadmap = [
	{ icon: "cpu", state: "In progress", title: "Real engine runs", text: "Build a game and run it from start to finish through REFORGEON itself." },
	{ icon: "sliders", state: "Planned", title: "In-game menu", text: "Press F1 to change graphics, audio and controls while a game runs." },
	{ icon: "save", state: "Planned", title: "Saves in the launcher", text: "Manage the saves of each game in the launcher. Today the command line does it." },
	{ icon: "puzzle", state: "Planned", title: "Mods", text: "Replace game data and apply memory patches." },
	{ icon: "compass", state: "Planned", title: "Gamepad navigation", text: "Use the launcher with a gamepad. Today it works with a keyboard." },
	{ icon: "package", state: "Planned", title: "Installer", text: "Set up REFORGEON without unpacking a zip." },
] as const;
