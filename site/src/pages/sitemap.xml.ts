import type { APIRoute } from "astro";
import { getCollection } from "astro:content";
import { site, withBase } from "@/lib/site";

export const GET: APIRoute = async () => {
	const docs = await getCollection("docs");
	const paths = ["/", "/changelog/", ...docs.map((d) => `/docs/${d.id}/`)];
	const urls = paths.map((p) => `\t<url><loc>${site.origin}${withBase(p)}</loc></url>`).join("\n");
	return new Response(
		`<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`,
		{ headers: { "Content-Type": "application/xml; charset=utf-8" } },
	);
};
