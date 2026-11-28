/** Interface strings of the site chrome (English only). Client-safe: no file system access here. */
export const ui = {
	skipToContent: "Skip to content",
	logoLabel: "PS2-REFORGE home",
	home: "Home",
	docs: "Docs",
	compatibility: "Compatibility",
	changelog: "Changelog",
	changelogTitle: "Changelog",
	changelogDescription: "Every release of PS2-REFORGE, with a link to the commit behind each change.",
	changelogNote: "Release notes are written in English.",
	releases: "Releases",
	jumpToRelease: "Jump to a release",
	githubTooltip: "GitHub repository",
	githubLabel: "PS2-REFORGE on GitHub",
	openNavigation: "Open navigation",
	closeNavigation: "Close navigation",
	navigation: "Navigation",
	documentation: "Documentation",
	onThisPage: "On this page",
	colorTheme: "Color theme",
	lightTheme: "Light theme",
	darkTheme: "Dark theme",
	systemTheme: "System theme",
	lastUpdated: "Last updated",
	editOnGitHub: "Edit this page on GitHub",
	pagination: "Pagination",
	previous: "Previous",
	next: "Next",
	notFoundTitle: "Page not found",
	notFoundBody: "The page you are looking for does not exist or has moved.",
	goToIntroduction: "Go to the introduction",
	searchDocs: "Search documentation",
	searchPlaceholder: "Search the docs…",
	searchButton: "Search…",
	noResults: "No results for",
	searchFailed: "Search index could not be loaded.",
} as const;

/** A date written as `YYYY-MM-DD`, printed in UTC. */
export function formatUpdated(iso: string): string {
	return new Intl.DateTimeFormat("en", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" }).format(
		new Date(iso),
	);
}
