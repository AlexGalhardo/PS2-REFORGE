// Adapted from stuarty/site (MIT, same author).
import { Link } from "@/components/link";
import { withBase } from "@/lib/site";
import { ui as t } from "@/lib/ui-text";

/**
 * The project logo: dark ink on light backgrounds, white on dark ones. The link keeps its accessible name
 * (`aria-label`); each image has the project name as `alt`; only the one for the active theme is displayed.
 */
export function Logo() {
	return (
		<Link href="/" aria-label={t.logoLabel} className="flex shrink-0 items-center rounded-md max-sm:min-h-[44px]">
			<img
				src={withBase("/brand/logo-light.png")}
				alt="PS2-REFORGE"
				width={397}
				height={96}
				className="h-7 w-auto max-w-none sm:h-8 dark:hidden"
			/>
			<img
				src={withBase("/brand/logo-dark.png")}
				alt="PS2-REFORGE"
				width={397}
				height={96}
				className="hidden h-7 w-auto max-w-none sm:h-8 dark:block"
			/>
		</Link>
	);
}
