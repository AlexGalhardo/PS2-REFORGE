// Adapted from stuarty/site (MIT, same author).
import { useEffect, useState } from "react";
import { Monitor, Moon, Sun } from "lucide-react";
import { ui as t } from "@/lib/ui-text";

const OPTIONS = [
	{ value: "light", label: "lightTheme", icon: Sun },
	{ value: "dark", label: "darkTheme", icon: Moon },
	{ value: "system", label: "systemTheme", icon: Monitor },
] as const;

type Theme = (typeof OPTIONS)[number]["value"];

const STORAGE_KEY = "theme";

function preferredDark(theme: Theme): boolean {
	if (theme === "dark") return true;
	if (theme === "light") return false;
	return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function applyTheme(theme: Theme): void {
	document.documentElement.classList.toggle("dark", preferredDark(theme));
}

export function ThemeToggle() {
	const [theme, setThemeState] = useState<Theme>("system");

	useEffect(() => {
		let stored: string | null = null;
		try {
			stored = localStorage.getItem(STORAGE_KEY);
		} catch {
			// Storage can be blocked; the site follows the system theme.
		}
		const initial: Theme = stored === "light" || stored === "dark" || stored === "system" ? stored : "system";
		setThemeState(initial);
		applyTheme(initial);
	}, []);

	useEffect(() => {
		if (theme !== "system") return;
		const media = window.matchMedia("(prefers-color-scheme: dark)");
		const onChange = () => applyTheme("system");
		media.addEventListener("change", onChange);
		return () => media.removeEventListener("change", onChange);
	}, [theme]);

	const setTheme = (value: Theme) => {
		try {
			localStorage.setItem(STORAGE_KEY, value);
		} catch {
			// Not persisted; still applied for this page.
		}
		applyTheme(value);
		setThemeState(value);
	};

	const current = OPTIONS.find((o) => o.value === theme) ?? OPTIONS[2];
	const next = OPTIONS[(OPTIONS.indexOf(current) + 1) % OPTIONS.length];
	const CurrentIcon = current.icon;

	return (
		<>
			{/* A phone has no room for three 44 px targets in the bar: one button steps through the three themes. */}
			<button
				type="button"
				aria-label={`${t.colorTheme}: ${t[current.label]}`}
				onClick={() => setTheme(next.value)}
				className="-mr-[14px] inline-flex size-[44px] items-center justify-center rounded-lg text-muted transition-colors hover:bg-hover hover:text-fg focus-visible:-outline-offset-2 sm:hidden"
			>
				<CurrentIcon aria-hidden className="size-[18px]" />
			</button>
			<div
				role="radiogroup"
				aria-label={t.colorTheme}
				className="hidden items-center gap-0.5 rounded-full border border-border-strong p-0.5 sm:flex"
			>
				{OPTIONS.map(({ value, label: key, icon: Icon }) => {
					const active = theme === value;
					return (
						<button
							key={value}
							type="button"
							role="radio"
							aria-checked={active}
							aria-label={t[key]}
							title={t[key]}
							onClick={() => setTheme(value)}
							className={`inline-flex size-7 items-center justify-center rounded-full transition-colors ${
								active ? "bg-hover text-fg" : "text-faint hover:text-fg"
							}`}
						>
							<Icon aria-hidden className="size-3.5" />
						</button>
					);
				})}
			</div>
		</>
	);
}
