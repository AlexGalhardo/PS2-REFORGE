/** One line of search-index.json: a page, or a heading of a page when `heading` is set. */
export type SearchEntry = { href: string; title: string; category: string; heading?: string; text: string };
