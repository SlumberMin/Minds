/** Async FIFO shared by replay and the desktop event bridge. */

type Waiter<T> = (result: IteratorResult<T>) => void;

export class AsyncQueue<T> {
	#items: T[] = [];
	#waiters: Waiter<T>[] = [];
	#ended = false;

	push(item: T): void {
		if (this.#ended) return;
		const waiter = this.#waiters.shift();
		if (waiter) {
			waiter({ done: false, value: item });
			return;
		}
		this.#items.push(item);
	}

	/** Marks the queue finished; pending waiters resolve with `done`. */
	end(): void {
		this.#ended = true;
		for (const waiter of this.#waiters.splice(0)) {
			waiter({ done: true, value: undefined });
		}
	}

	get ended(): boolean {
		return this.#ended;
	}

	get size(): number {
		return this.#items.length;
	}

	async next(): Promise<IteratorResult<T>> {
		const item = this.#items.shift();
		if (item !== undefined) return { done: false, value: item };
		if (this.#ended) return { done: true, value: undefined };
		return new Promise<IteratorResult<T>>((resolve) => {
			this.#waiters.push(resolve);
		});
	}

	[Symbol.asyncIterator](): AsyncIterator<T> {
		let finished = false;
		let pending: ((result: IteratorResult<T>) => void) | null = null;
		return {
			next: (): Promise<IteratorResult<T>> => {
				if (finished) return Promise.resolve({ done: true, value: undefined });
				const item = this.#items.shift();
				if (item !== undefined) return Promise.resolve({ done: false, value: item });
				if (this.#ended) return Promise.resolve({ done: true, value: undefined });
				return new Promise<IteratorResult<T>>((resolve) => {
					pending = resolve;
					this.#waiters.push(resolve);
				});
			},
			return: (): Promise<IteratorResult<T>> => {
				finished = true;
				if (pending !== null) {
					// Detach this iterator's waiter so a later push is not
					// swallowed by a consumer that has already gone away.
					const index = this.#waiters.indexOf(pending);
					if (index >= 0) this.#waiters.splice(index, 1);
					pending({ done: true, value: undefined });
					pending = null;
				}
				return Promise.resolve({ done: true, value: undefined });
			},
		};
	}
}
