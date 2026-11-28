// The copy of the landing page. Every claim follows the code, docs/compatibility/matrix.md and docs/plans/00-roadmap.md:
// what has not shipped is listed only in `roadmap`.
import type { ImageMetadata } from "astro";
import detailDark from "@/assets/launcher/detail-dark.png";
import detailLight from "@/assets/launcher/detail-light.png";
import jobsDark from "@/assets/launcher/jobs-dark.png";
import jobsLight from "@/assets/launcher/jobs-light.png";
import libraryDark from "@/assets/launcher/library-dark.png";
import libraryLight from "@/assets/launcher/library-light.png";
import settingsDark from "@/assets/launcher/settings-dark.png";
import settingsLight from "@/assets/launcher/settings-light.png";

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

export interface Step {
	id: string;
	title: string;
	text: string;
	screen: Screen;
	/** A step shows the part it talks about, large enough to read. The whole window opens on a click. */
	crop: Crop;
}

export const library: Screen = {
	dark: libraryDark,
	light: libraryLight,
	alt: "The launcher's library: sample games with a title, a serial and a compatibility level on each card, a search box, an Add disc button, and filters by state and compatibility.",
	phone: { x: 258, y: 8, w: 608 },
};

export const steps: readonly Step[] = [
	{
		id: "add",
		title: "Add your disc",
		text: "Give the launcher the path of a disc image you made. It reads the image and shows what it found before you add it.",
		screen: {
			...library,
			alt: "The top of the launcher's library: buttons to sort, change the view, scan library folders and add a disc, above three sample games.",
			phone: { x: 666, y: 50, w: 608 },
		},
		crop: { x: 666, y: 50, w: 608 },
	},
	{
		id: "check",
		title: "Check the evidence",
		text: "Each game has a page with its level, the evidence behind it and what the next level still needs.",
		screen: {
			dark: detailDark,
			light: detailLight,
			alt: "The page of a sample game: its title, serial and level, buttons to play, build again, analyse and open its settings, and an evidence ladder that names what proves each level.",
			phone: { x: 258, y: 28, w: 634 },
		},
		crop: { x: 256, y: 24, w: 1024 },
	},
	{
		id: "build",
		title: "Follow the build",
		text: "See each build stage as it runs, with its time and the engine log. You can copy the log or cancel the job.",
		screen: {
			dark: jobsDark,
			light: jobsLight,
			alt: "A sample build in progress: a progress bar, six stages with three finished and one running, and an engine log with a warning about a skipped block.",
			phone: { x: 566, y: 4, w: 712 },
		},
		crop: { x: 562, y: 4, w: 718 },
	},
	{
		id: "tune",
		title: "Set it your way",
		text: "Change settings for every game or just one. Each row shows where its value comes from, and Reset clears your change.",
		screen: {
			dark: settingsDark,
			light: settingsLight,
			alt: "The global settings: library folders, engine, engine version and build jobs. Each row shows its configuration key and where its value comes from.",
			phone: { x: 260, y: 20, w: 640 },
		},
		crop: { x: 256, y: 20, w: 1024 },
	},
];

/** What each level needs, shortened from site/content/docs/compatibility.md. The names come from lib/levels.ts. */
export const phases = [
	{
		title: "Build",
		text: "From a disc image to a finished program.",
		levels: [
			["C0", "Nothing is known yet"],
			["C1", "Serial, region and boot file recorded"],
			["C2", "Metadata report exists"],
			["C3", "Every build stage succeeded"],
		],
	},
	{
		title: "Experimental",
		text: "The program starts and responds.",
		levels: [
			["C4", "First picture without a crash"],
			["C5", "Menus respond to input"],
		],
	},
	{
		title: "Playable",
		text: "Someone has played it, and there is a record.",
		levels: [
			["C6", "Interactive play confirmed"],
			["C7", "Thirty minutes without a crash"],
			["C8", "Main story played to the end"],
			["C9", "Every goal on its page met"],
		],
	},
] as const;

export const promises = [
	{
		icon: "disc",
		title: "Bring your own disc",
		text: "You make the image from a disc you own. The project never distributes games, BIOS files, firmware, keys or game assets.",
	},
	{
		icon: "drive",
		title: "Your image stays intact",
		text: "PS2-REFORGE only reads your disc image. The rebuilt program is made on your machine and stays there.",
	},
	{
		icon: "eye-off",
		title: "No telemetry",
		text: "The network is used only when you start or enable it. On the command line, --offline turns it off.",
	},
] as const;

/** Real output formats (crates/reforge-cli/src/render/human.rs) with made-up serials and values. */
export const commands = [
	{
		id: "identify",
		label: "Identify",
		command: "reforge identify game.iso",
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
		command: "reforge library list",
		output: [
			"GAME ID     TITLE       STATE     LEVEL  REGION",
			"SLUS-00001  SLUS-00001  imported  C2     NTSC-U",
			"SLUS-00002  SLUS-00002  imported  C1     NTSC-U",
		],
	},
	{
		id: "analyze",
		label: "Analyse",
		command: "reforge analyze SLUS-00001",
		output: [
			"Game ID      SLUS-00001",
			"Executable   ELF32 little-endian MIPS, entry 0x00100008",
			"Segments     2 loadable (1 executable)",
			"Code words   950,272 swept; 1.3% not classified as instructions",
			"Call stubs   120 kernel-call stubs; 20 other syscall words",
			"IOP modules  3 (1 embedded, 2 as disc files)",
			"VU regions   3 candidates (heuristic)",
			"Evidence     C2 satisfied",
			"Written      games/SLUS-00001/analysis.json",
		],
	},
] as const;

export const commandNotes = [
	{ icon: "code", title: "Ready for scripts", text: "Add --json for a machine-readable result. Every exit code is documented." },
	{ icon: "library", title: "The whole flow", text: "Identify, analyse, build, run and report, one command at a time." },
	{ icon: "doctor", title: "Check your setup", text: "Run reforge doctor to find problems with your environment." },
] as const;

export const roadmap = [
	{ icon: "cpu", state: "In progress", title: "Real engine runs", text: "Pin the engine, then build and run games through PS2-REFORGE itself." },
	{ icon: "sliders", state: "Planned", title: "In-game menu", text: "Press F1 to change graphics, audio and controls while a game runs." },
	{ icon: "save", state: "Planned", title: "Saves", text: "Manage the saves of each game." },
	{ icon: "puzzle", state: "Planned", title: "Mods", text: "Replace game data and apply memory patches." },
	{ icon: "compass", state: "Planned", title: "Gamepad navigation", text: "Use the launcher with a gamepad. Today it works with a keyboard." },
	{ icon: "package", state: "Planned", title: "Installer", text: "Install PS2-REFORGE without building it from source." },
] as const;
