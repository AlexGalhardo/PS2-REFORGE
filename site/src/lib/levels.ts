/** Compatibility levels as in docs/sdds/000-shared-definitions.md section 5; glyphs from design system B. */
export const levels = [
	{ code: "C0", name: "Not tested", glyph: "?" },
	{ code: "C1", name: "Disc identified", glyph: "◇" },
	{ code: "C2", name: "Executable analysed", glyph: "◇" },
	{ code: "C3", name: "Recompilation completed", glyph: "◆" },
	{ code: "C4", name: "Boots", glyph: "▲" },
	{ code: "C5", name: "Menus work", glyph: "▲" },
	{ code: "C6", name: "Gameplay started", glyph: "●" },
	{ code: "C7", name: "Gameplay stable", glyph: "●" },
	{ code: "C8", name: "Campaign completed", glyph: "★" },
	{ code: "C9", name: "Full compatibility", glyph: "★" },
] as const;
