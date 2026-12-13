import { create } from "zustand";
import { listTraces, loadTrace, type TraceDetail, type TraceSummary } from "../../../bridge/trace";

interface TraceStore {
	traces: TraceSummary[];
	selectedTraceId: string | null;
	selectedTrace: TraceDetail | null;
	selectedSpanId: string | null;
	loading: boolean;
	error: string | null;
	detailError: string | null;
	refresh: () => Promise<void>;
	selectTrace: (traceId: string | null) => Promise<void>;
	selectSpan: (spanId: string | null) => void;
}

export const TRACE_LIMIT = 100;

export async function readRecord<T>(request: Promise<T>): Promise<T> {
	let timer: ReturnType<typeof setTimeout> | undefined;
	try {
		return await Promise.race([
			request,
			new Promise<never>((_, reject) => {
				timer = setTimeout(() => reject(new Error("读取超时")), 60_000);
			}),
		]);
	} finally {
		clearTimeout(timer);
	}
}

export const useTraceStore = create<TraceStore>()((set, get) => {
	let selection = 0;
	return {
		traces: [],
		selectedTraceId: null,
		selectedTrace: null,
		selectedSpanId: null,
		loading: false,
		error: null,
		detailError: null,

		refresh: async () => {
			if (get().loading) return;
			set({ loading: true, error: null });
			try {
				const traces = await readRecord(listTraces({ limit: TRACE_LIMIT }));
				const { selectedTraceId, selectTrace } = get();
				set({ traces, loading: false });
				if (selectedTraceId !== null) {
					const current = traces.find((item) => item.id === selectedTraceId);
					await selectTrace(current?.id ?? null);
				}
			} catch (error) {
				set({ error: error instanceof Error ? error.message : String(error), loading: false });
			}
		},

		selectTrace: async (traceId) => {
			// A → B → A may finish in any order, even when the same id is selected twice.
			const request = ++selection;
			set({
				selectedTraceId: traceId,
				selectedTrace: null,
				selectedSpanId: null,
				detailError: null,
			});
			if (traceId === null) return;
			try {
				const detail = await readRecord(loadTrace(traceId));
				if (request === selection) set({ selectedTrace: detail });
			} catch (error) {
				if (request === selection) {
					set({ detailError: error instanceof Error ? error.message : String(error) });
				}
			}
		},

		selectSpan: (spanId) => set({ selectedSpanId: spanId }),
	};
});
