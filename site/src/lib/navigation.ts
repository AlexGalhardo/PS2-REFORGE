import { getCollection } from "astro:content";
import type { NavGroup } from "./nav-types";

/** The sidebar: group titles and page slugs (files in content/docs) in display order. */
const GROUPS: { title: string; pages: string[] }[] = [
	{ title: "Start here", pages: ["introduction", "getting-started", "install"] },
	{ title: "Using the project", pages: ["cli", "compatibility", "in-game-menu"] },
	{ title: "Project", pages: ["faq", "legal"] },
];

export const docsOrder = GROUPS.flatMap((g) => g.pages);

export async function getNavGroups(): Promise<NavGroup[]> {
	const docs = await getCollection("docs");
	const title = new Map(docs.map((d) => [d.id, d.data.title]));
	return GROUPS.map((g) => ({
		title: g.title,
		items: g.pages.map((slug) => {
			const t = title.get(slug);
			if (!t) throw new Error(`navigation lists a missing page: ${slug}`);
			return { href: `/docs/${slug}`, title: t };
		}),
	}));
}
