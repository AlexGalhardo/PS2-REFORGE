// Adapted from stuarty/site (MIT, same author).
import { useEffect, useState, lazy, Suspense } from "react";
import { Search } from "lucide-react";
import { Link } from "@/components/link";
import { Logo } from "@/components/logo";
import { MobileNav } from "@/components/mobile-nav";
import { ThemeToggle } from "@/components/theme-toggle";
import type { NavGroup } from "@/lib/nav-types";
import { ui as t } from "@/lib/ui-text";
import { site } from "@/lib/site";

// The dialog loads on the first open, not with the header.
const SearchDialog = lazy(() => import("@/components/search-dialog").then((m) => ({ default: m.SearchDialog })));

function SearchLauncher() {
	const [opened, setOpened] = useState(false);
	const [open, setOpen] = useState(false);
	const [mac, setMac] = useState(false);

	useEffect(() => {
		setMac(/Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent));
		function onKey(e: KeyboardEvent) {
			if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey)) {
				e.preventDefault();
				setOpened(true);
				setOpen((v) => !v);
			}
		}
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, []);

	return (
		<>
			<button
				type="button"
				aria-label={t.searchDocs}
				onClick={() => {
					setOpened(true);
					setOpen(true);
				}}
				className="flex min-w-0 items-center gap-2 rounded-lg text-sm text-faint transition-colors hover:text-fg max-sm:size-[44px] max-sm:justify-center sm:h-9 sm:w-36 lg:w-48 xl:w-64 sm:border sm:border-border-strong sm:bg-subtle sm:pr-1.5 sm:pl-2.5"
			>
				<Search aria-hidden className="size-4 shrink-0" />
				<span className="hidden min-w-0 flex-1 truncate text-left sm:inline">{t.searchButton}</span>
				<kbd className="hidden rounded border border-border-strong bg-bg px-1.5 py-0.5 font-sans text-[0.6875rem] font-medium whitespace-nowrap text-faint lg:inline">
					{mac ? "⌘K" : "Ctrl K"}
				</kbd>
			</button>
			{opened ? (
				<Suspense fallback={null}>
					<SearchDialog open={open} onOpenChange={setOpen} />
				</Suspense>
			) : null}
		</>
	);
}

function GitHubIcon({ className }: { className?: string }) {
	return (
		<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden className={className}>
			<path d="M12 .5C5.65.5.5 5.65.5 12a11.5 11.5 0 0 0 7.86 10.92c.58.1.79-.25.79-.56v-2c-3.2.7-3.87-1.37-3.87-1.37-.53-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.68 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.41-2.69 5.39-5.25 5.67.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
		</svg>
	);
}

const NAV_LINK =
	"hidden h-9 items-center rounded-lg px-2.5 text-sm font-semibold text-muted transition-colors hover:bg-hover hover:text-fg sm:inline-flex";

// Compatibility is in the mobile menu and shows in the bar only from lg, so the bar never wraps.
const NAV_LINK_WIDE =
	"hidden h-9 items-center rounded-lg px-2.5 text-sm font-semibold text-muted transition-colors hover:bg-hover hover:text-fg lg:inline-flex";

export function Header({ groups, current }: { groups: NavGroup[]; current?: "changelog" }) {
	return (
		<header
			className="sticky top-0 z-40 h-(--header-h) border-b border-border bg-bg/85 backdrop-blur-md supports-[backdrop-filter]:bg-bg/75"
			data-site-chrome
		>
			<div className="site-container flex h-full items-center gap-2 sm:gap-3 lg:grid lg:grid-cols-[minmax(14rem,auto)_minmax(0,1fr)_auto] lg:gap-x-3">
				<div className="flex items-center gap-1 sm:gap-3">
					<MobileNav groups={groups} current={current} />
					<Logo />
				</div>
				<div className="flex min-w-0 flex-1 justify-end sm:justify-center">
					<SearchLauncher />
				</div>
				<div className="flex items-center justify-end gap-0 sm:gap-1.5">
					<Link href="/docs/introduction" className={NAV_LINK}>
						{t.docs}
					</Link>
					<Link href="/docs/compatibility" className={NAV_LINK_WIDE}>
						{t.compatibility}
					</Link>
					<Link
						href="/changelog"
						aria-current={current === "changelog" ? "page" : undefined}
						className={`${NAV_LINK} ${current === "changelog" ? "bg-hover text-fg" : ""}`}
					>
						{t.changelog}
					</Link>
					<a
						href={site.repo}
						target="_blank"
						rel="noreferrer"
						aria-label={t.githubLabel}
						title={t.githubTooltip}
						className="inline-flex size-9 items-center justify-center rounded-lg text-muted transition-colors hover:bg-hover hover:text-fg max-sm:size-[44px] max-[380px]:hidden"
					>
						<GitHubIcon className="size-4" />
					</a>
					<ThemeToggle />
				</div>
			</div>
		</header>
	);
}
