// Draws the embers away from the main thread, so they cannot slow down scrolling or clicks.
import { drawEmbers, drawSprites, type Theme } from "./ember-engine";

/** What the page sends. The canvas comes once, with the first message. */
export interface EmberMessage {
	canvas?: OffscreenCanvas;
	width: number;
	height: number;
	theme: Theme;
	running: boolean;
}

/** 30 frames a second. The 4 ms let a frame that comes slightly early count. */
const FRAME = 1000 / 30 - 4;

const makeContext = (size: number): OffscreenCanvasRenderingContext2D => {
	const context = new OffscreenCanvas(size, size).getContext("2d");
	if (!context) throw new Error("This browser cannot draw the embers");
	return context;
};

let ctx: OffscreenCanvasRenderingContext2D | null = null;
let sprites: OffscreenCanvas[] = [];
let theme: Theme | undefined;
let request = 0;
let last = 0;
/** The embers' own clock. It stops while they are paused, so they go on from the same place. */
let clock = 0;

const draw = (): void => {
	if (ctx) drawEmbers(ctx, sprites, ctx.canvas.width, ctx.canvas.height, clock / 1000);
};

const frame = (now: number): void => {
	request = requestAnimationFrame(frame);
	if (now - last < FRAME) return;
	clock += Math.min(now - last, 100);
	last = now;
	draw();
};

addEventListener("message", ({ data }: MessageEvent<EmberMessage>) => {
	if (data.canvas) ctx = data.canvas.getContext("2d");
	if (!ctx) return;
	if (theme !== data.theme) {
		theme = data.theme;
		sprites = drawSprites(theme, makeContext);
	}
	if (ctx.canvas.width !== data.width || ctx.canvas.height !== data.height) {
		ctx.canvas.width = data.width;
		ctx.canvas.height = data.height;
	}
	cancelAnimationFrame(request);
	draw();
	if (data.running) {
		last = performance.now();
		request = requestAnimationFrame(frame);
	}
});
