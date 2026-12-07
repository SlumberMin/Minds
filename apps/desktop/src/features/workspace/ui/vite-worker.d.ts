/** Vite's `?worker` import suffix yields a Worker constructor. */
declare module "*?worker" {
	const WorkerFactory: new () => Worker;
	export default WorkerFactory;
}
