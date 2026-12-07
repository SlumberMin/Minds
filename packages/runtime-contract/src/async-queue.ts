/** Minimal async FIFO used by the replay runtime. Not exported from the package. */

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

	async *[Symbol.asyncIterator](): AsyncIterator<T> {
		while (true) {
			const result = await this.next();
			if (result.done) return;
			yield result.value;
		}
	}
}
