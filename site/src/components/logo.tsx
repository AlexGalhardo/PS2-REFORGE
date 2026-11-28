// Adapted from stuarty/site (MIT, same author).
import { Link } from "@/components/link";
import { ui as t } from "@/lib/ui-text";

/**
 * Text wordmark placeholder. The owner is choosing the logo: when it exists, replace the body of this
 * component with an <img> of public/brand/logo-light.svg and logo-dark.svg (TASK-401). Nothing else changes.
 */
export function Logo() {
	return (
		<Link href="/" aria-label={t.logoLabel} className="flex shrink-0 items-center rounded-md max-sm:min-h-[44px]">
			<span className="text-[1.0625rem] font-semibold tracking-tight text-fg">
				PS2<span className="text-accent">-</span>REFORGE
			</span>
		</Link>
	);
}
