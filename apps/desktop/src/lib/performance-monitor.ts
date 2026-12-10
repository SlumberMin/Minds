/**
 * Lightweight performance measurement built on `performance.mark` /
 * `performance.measure`. Only emits console output in dev mode; production
 * builds record marks silently so Chrome DevTools can still inspect them.
 *
 * The goal is baseline data, not optimisation: every measurement point the
 * roadmap names (session switch, reducer cost, message list render) gets a
 * pair of marks and a logged summary.
 */

const DEV = import.meta.env.DEV;

/** Rolling window for averaging reducer timings. */
const WINDOW = 100;
const reducerSamples: number[] = [];

/** Start a named measurement. Returns the mark name to pass to `end`. */
export function start(name: string): string {
	const mark = `perf:${name}:${performance.now().toFixed(0)}`;
	performance.mark(mark);
	return mark;
}

/** End a measurement started with `start`. Logs in dev mode. */
export function end(name: string, startMark: string, detail?: string): number {
	const endMark = `${startMark}:end`;
	performance.mark(endMark);
	const measure = performance.measure(name, startMark, endMark);
	const duration = measure.duration;
	if (DEV) {
		const suffix = detail ? ` (${detail})` : "";
		// biome-ignore lint/suspicious/noConsole: intentional dev-only output
		console.debug(`[perf] ${name}: ${duration.toFixed(1)}ms${suffix}`);
	}
	return duration;
}

/** Wrap a synchronous function call and measure its duration. */
export function measureReducer<T>(name: string, fn: () => T): T {
	const mark = start(name);
	try {
		return fn();
	} finally {
		const duration = end(name, mark);
		reducerSamples.push(duration);
		if (reducerSamples.length > WINDOW) {
			reducerSamples.shift();
		}
		if (DEV && reducerSamples.length === WINDOW) {
			const avg = reducerSamples.reduce((sum, value) => sum + value, 0) / WINDOW;
			// biome-ignore lint/suspicious/noConsole: intentional dev-only output
			console.debug(`[perf] ${name}: ${avg.toFixed(2)}ms avg (last ${WINDOW})`);
		}
	}
}

/** Measure a component render by wrapping its body. */
export function measureRender<T>(name: string, fn: () => T, detail?: string): T {
	const mark = start(name);
	try {
		return fn();
	} finally {
		end(name, mark, detail);
	}
}
