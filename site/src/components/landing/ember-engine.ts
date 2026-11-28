// Draws the embers of the landing. A frame depends only on the time and the size, so there is no state to keep, and
// the first frame is already full of embers. Each time an ember starts again it gets a new place, path, shape and
// size, so no pattern repeats.

/**
 * How many embers there are, and how often new ones appear. Change only this line to have more or fewer.
 * `desktop` and `phone` are the embers alive for each million CSS pixels, and `most` is the limit. Each ember lives
 * from `shortest` to `longest` seconds, so shorter lives mean that new ones appear more often.
 */
const EMBERS = { desktop: 63, phone: 91, most: 140, shortest: 5, longest: 11 };

export type Theme = "dark" | "light";
export type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

/** How many embers are alive in a layer of this size. */
export function emberCount(width: number, height: number): number {
	const density = width < 768 ? EMBERS.phone : EMBERS.desktop;
	return Math.min(EMBERS.most, Math.round((width * height * density) / 1_000_000));
}

/** The colours of a glow, from its hot core to its edge. On the light page they are deeper, so they read as fire. */
const GLOWS: Record<Theme, readonly (readonly [number, string][])[]> = {
	dark: [
		[[0, "#fff6cf"], [0.1, "#ffe08a"], [0.2, "#ffa632"], [0.34, "rgb(255 110 26 / 0.5)"], [0.6, "rgb(255 84 16 / 0.16)"], [1, "rgb(255 70 10 / 0)"]],
		[[0, "#ffeeb0"], [0.1, "#ffc24d"], [0.2, "#ff8a1f"], [0.34, "rgb(255 92 20 / 0.5)"], [0.6, "rgb(255 70 12 / 0.15)"], [1, "rgb(255 60 8 / 0)"]],
		[[0, "#ffd98a"], [0.11, "#ff9a3a"], [0.21, "#ff6a1a"], [0.36, "rgb(240 66 12 / 0.45)"], [0.62, "rgb(230 50 8 / 0.13)"], [1, "rgb(220 40 4 / 0)"]],
	],
	light: [
		[[0, "#ffd21f"], [0.11, "#ffab00"], [0.21, "#ff6a00"], [0.33, "rgb(255 92 0 / 0.5)"], [0.6, "rgb(255 120 30 / 0.2)"], [1, "rgb(255 150 60 / 0)"]],
		[[0, "#ffc400"], [0.11, "#ff8c00"], [0.21, "#f95300"], [0.33, "rgb(250 80 0 / 0.5)"], [0.6, "rgb(255 110 24 / 0.2)"], [1, "rgb(255 140 50 / 0)"]],
		[[0, "#ffa800"], [0.11, "#ff6f00"], [0.21, "#ee3d00"], [0.33, "rgb(240 62 0 / 0.46)"], [0.6, "rgb(250 100 20 / 0.18)"], [1, "rgb(255 130 44 / 0)"]],
	],
};

/**
 * Each shape is made of parts, so no spark is a round ball. A part has its place, its radius, how flat it is and its
 * angle. The first three are parts of half the sprite's size.
 */
const SHAPES: readonly (readonly [x: number, y: number, radius: number, flat: number, angle: number][])[] = [
	[[0, 0, 0.98, 0.78, 0.3], [0.2, -0.12, 0.55, 0.8, -0.6]],
	[[0.04, 0.03, 0.95, 0.7, -0.4], [-0.22, 0.1, 0.5, 0.85, 0.9], [0.22, 0.13, 0.34, 0.8, 0]],
	[[0, 0, 0.98, 0.6, 0.12], [0.26, 0.04, 0.45, 0.8, 0.5]],
];
/** More pixels than the largest spark on screen, so none looks blurred. */
const SPRITE = 64;

/** Draws each colour in each shape once. A frame only copies them, which is much cheaper than drawing the glow again. */
export function drawSprites<T extends Context>(theme: Theme, context: (size: number) => T): T["canvas"][] {
	const half = SPRITE / 2;
	return GLOWS[theme].flatMap((stops) =>
		SHAPES.map((parts) => {
			const ctx = context(SPRITE);
			for (const [x, y, radius, flat, angle] of parts) {
				const r = radius * half;
				const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, r);
				for (const [at, colour] of stops) glow.addColorStop(at, colour);
				ctx.setTransform(1, 0, 0, 1, half * (1 + x), half * (1 + y));
				ctx.rotate(angle);
				ctx.scale(1, flat);
				ctx.fillStyle = glow;
				ctx.fillRect(-r, -r, r * 2, r * 2);
			}
			return ctx.canvas;
		}),
	);
}

/** A number from 0 to 1 that depends only on its seed. */
function random(seed: number): number {
	const n = Math.sin(seed * 12.9898) * 43758.5453;
	return n - Math.floor(n);
}

/** Draws one frame. `width` and `height` are in CSS pixels, and `seconds` is the time. */
export function drawEmbers(ctx: Context, sprites: readonly CanvasImageSource[], width: number, height: number, seconds: number): void {
	ctx.setTransform(1, 0, 0, 1, 0, 0);
	ctx.clearRect(0, 0, width, height);
	const count = emberCount(width, height);
	for (let i = 0; i < count; i++) {
		const life = EMBERS.shortest + (EMBERS.longest - EMBERS.shortest) * random(i + 0.1);
		const lives = seconds / life + random(i + 0.2);
		const age = lives % 1;
		const seed = i * 97 + Math.floor(lives) * 13.7;

		// Two slow waves, at 0.5 to 1.4 Hz and 0.3 Hz. This is far below three flashes a second (WCAG 2.3.1).
		// Some sparks burn almost steadily and others flicker a lot.
		const turn = random(seed + 4) * Math.PI * 2;
		const flicker = 0.08 + 0.36 * random(seed + 9);
		const wave = 0.65 * Math.sin(seconds * (3 + 6 * random(i + 0.3)) + turn) + 0.35 * Math.sin(seconds * 1.9 + turn * 2);
		const alpha = Math.min(1, age / 0.1) * Math.min(1, (1 - age) / 0.35) * (1 - flicker * (0.5 - 0.5 * wave));
		const sprite = sprites[Math.floor(random(seed + 8) * sprites.length)];
		if (alpha < 0.02 || !sprite) continue;

		// Some start below the layer and others in it, so every height has embers. The footer is always at the bottom.
		const fromY = height * (0.3 + 0.95 * random(seed));
		const rise = height * (0.3 + 0.5 * random(seed + 1));
		const fromX = random(seed + 6) * width;
		const drift = (random(seed + 2) - 0.45) * 150;
		const bends = 5 + 8 * random(seed + 3);
		const bend = 6 + 18 * random(seed + 5);
		const x = fromX + drift * age + Math.sin(age * bends + turn) * bend;
		const y = fromY - rise * age * (0.75 + 0.25 * age);

		// The direction of the path here. About a quarter of the sparks are stretched along it, and the others a little.
		const direction = Math.atan2(-rise * (0.75 + 0.5 * age), drift + Math.cos(age * bends + turn) * bends * bend);
		const long = random(seed + 10) < 0.25 ? 1.4 + 0.8 * random(seed + 11) : 1 + 0.2 * random(seed + 11);
		// Mostly small sparks, with a few larger ones. Each one shrinks as it burns out.
		const size = (17 + 23 * random(seed + 7) ** 2.5) * (1 - 0.4 * age);

		ctx.globalAlpha = alpha;
		ctx.setTransform(1, 0, 0, 1, x, y);
		ctx.rotate(direction);
		ctx.scale(long, 1 / Math.sqrt(long));
		ctx.drawImage(sprite, -size / 2, -size / 2, size, size);
	}
	ctx.globalAlpha = 1;
}
