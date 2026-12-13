/**
 * Trace store: owns the trace list and the currently selected trace.
 *
 * Traces are loaded on demand. The list refreshes when the user opens the
 * trace panel; the detail loads when a trace is selected.
 */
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

export const useTraceStore = create<TraceStore>()((set, get) => ({
	traces: [],
	selectedTraceId: null,
	selectedTrace: null,
	selectedSpanId: null,
	loading: false,
	error: null,
	detailError: null,

	refresh: async () => {
		set({ loading: true, error: null });
		try {
			const traces = await listTraces({ limit: 100 });
			set({ traces, loading: false });
		} catch (error) {
			set({ error: error instanceof Error ? error.message : String(error), loading: false });
		}
	},

	selectTrace: async (traceId) => {
		set({ selectedTraceId: traceId, selectedTrace: null, selectedSpanId: null, detailError: null });
		if (traceId === null) return;
		try {
			const detail = await loadTrace(traceId);
			// Only update if the selection hasn't changed while loading.
			if (get().selectedTraceId === traceId) {
				set({ selectedTrace: detail });
			}
		} catch (error) {
			if (get().selectedTraceId === traceId) {
				set({ detailError: error instanceof Error ? error.message : String(error) });
			}
		}
	},

	selectSpan: (spanId) => set({ selectedSpanId: spanId }),
}));
