import type { APIRoute } from "astro";
import { getCollection, render } from "astro:content";
import { docsOrder, getNavGroups } from "@/lib/navigation";
import type { SearchEntry } from "@/lib/search-types";

/** The plain text of a Markdown body: enough for matching, not for display. */
function plain(markdown: string): string {
	return markdown
		.replace(/```[\s\S]*?```/g, " ")
		.replace(/[`*_>|#]/g, " ")
		.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
		.replace(/\s+/g, " ")
		.trim();
}

export const GET: APIRoute = async () => {
	const docs = (await getCollection("docs")).sort((a, b) => docsOrder.indexOf(a.id) - docsOrder.indexOf(b.id));
	const groups = await getNavGroups();
	const entries: SearchEntry[] = [];
	for (const doc of docs) {
		const href = `/docs/${doc.id}`;
		const category = groups.find((g) => g.items.some((i) => i.href === href))?.title ?? "Docs";
		const body = plain(doc.body ?? "");
		entries.push({ href, title: doc.data.title, category, text: `${doc.data.description} ${body}`.slice(0, 600) });
		const { headings } = await render(doc);
		for (const h of headings.filter((x) => x.depth === 2 || x.depth === 3)) {
			entries.push({ href: `${href}#${h.slug}`, title: doc.data.title, category, heading: h.text, text: "" });
		}
	}
	return new Response(JSON.stringify(entries), { headers: { "Content-Type": "application/json" } });
};
