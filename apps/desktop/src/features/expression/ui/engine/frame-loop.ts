/**
 * One canvas, one RAF, and the discipline around it (after thinking-orbs, MIT):
 * stop when the page is hidden or the canvas is off screen, cap DPR at 2,
 * follow DPR changes (window moved to another monitor), cap the frame rate,
 * and release everything on destroy.
 */

export type DrawFn = (ctx: CanvasRenderingContext2D, now: number) => void;

export class FrameLoop {
	private readonly ctx: CanvasRenderingContext2D | null;
	private raf = 0;
	private last = 0;
	private fps = 60;
	private animate = true;
	private visible = typeof document === "undefined" || document.visibilityState !== "hidden";
	private onscreen = true;
	private destroyed = false;
	private io: IntersectionObserver | null = null;
	private dprQuery: MediaQueryList | null = null;

	constructor(
		private readonly canvas: HTMLCanvasElement,
		private readonly size: number,
		private readonly draw: DrawFn,
	) {
		this.ctx = canvas.getContext("2d");
		this.resize();
		document.addEventListener("visibilitychange", this.onVisibility);
		if (typeof IntersectionObserver !== "undefined") {
			this.io = new IntersectionObserver(([entry]) => {
				this.onscreen = entry?.isIntersecting ?? true;
				this.sync();
			});
			this.io.observe(canvas);
		}
	}

	configure(options: { fps: number; animate: boolean }): void {
		this.fps = Math.max(1, Math.min(60, options.fps));
		this.animate = options.animate;
		this.sync();
	}

	/** Draw one frame now, even when not animating (state changed while still). */
	invalidate(): void {
		if (this.destroyed || !this.ctx) return;
		this.draw(this.ctx, performance.now());
	}

	destroy(): void {
		if (this.destroyed) return;
		this.destroyed = true;
		if (this.raf) cancelAnimationFrame(this.raf);
		this.raf = 0;
		document.removeEventListener("visibilitychange", this.onVisibility);
		this.io?.disconnect();
		this.dprQuery?.removeEventListener("change", this.onDpr);
	}

	private running(): boolean {
		return !this.destroyed && this.animate && this.visible && this.onscreen && this.ctx !== null;
	}

	private sync(): void {
		if (this.running()) {
			if (!this.raf) this.raf = requestAnimationFrame(this.tick);
		} else if (this.raf) {
			cancelAnimationFrame(this.raf);
			this.raf = 0;
		}
	}

	private readonly tick = (now: number): void => {
		this.raf = 0;
		if (!this.running() || !this.ctx) return;
		if (now - this.last >= 1000 / this.fps - 2) {
			this.last = now;
			this.draw(this.ctx, now);
		}
		this.raf = requestAnimationFrame(this.tick);
	};

	private readonly onVisibility = (): void => {
		this.visible = document.visibilityState !== "hidden";
		this.sync();
	};

	private readonly onDpr = (): void => {
		this.resize();
		this.invalidate();
	};

	private resize(): void {
		const dpr = Math.min(2, window.devicePixelRatio || 1);
		this.canvas.width = Math.round(this.size * dpr);
		this.canvas.height = Math.round(this.size * dpr);
		this.canvas.style.width = `${this.size}px`;
		this.canvas.style.height = `${this.size}px`;
		this.ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
		this.dprQuery?.removeEventListener("change", this.onDpr);
		if (typeof window.matchMedia === "function") {
			this.dprQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
			this.dprQuery.addEventListener("change", this.onDpr);
		}
	}
}
