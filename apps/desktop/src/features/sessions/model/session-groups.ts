/**
 * Session grouping for the sidebar.
 *
 * A flat list of every conversation is unusable once there are hundreds; the
 * reader only ever asks "which one did I just have". Buckets are calendar days
 * in the reader's own timezone, because "yesterday" means their yesterday.
 */
import type { SessionSummaryDto } from "../../../bridge";

export type SessionBucket = "today" | "yesterday" | "earlier";

export interface SessionGroup {
	bucket: SessionBucket;
	label: string;
	sessions: SessionSummaryDto[];
}

const LABELS: Record<SessionBucket, string> = {
	today: "今天",
	yesterday: "昨天",
	earlier: "更早",
};

const ORDER: readonly SessionBucket[] = ["today", "yesterday", "earlier"];

/** Days since the epoch in local time, so DST shifts cannot move a bucket. */
function dayIndex(date: Date): number {
	return Math.floor(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000);
}

export function bucketOf(timestamp: string, now: Date = new Date()): SessionBucket {
	const date = new Date(timestamp);
	// An unparseable timestamp is not "today": it lands in the oldest bucket
	// rather than pretending to be recent.
	if (Number.isNaN(date.getTime())) return "earlier";
	const days = dayIndex(now) - dayIndex(date);
	if (days <= 0) return "today";
	if (days === 1) return "yesterday";
	return "earlier";
}

/** Groups in reading order; empty buckets are dropped. Order inside a bucket is the input's. */
export function groupSessions(
	sessions: readonly SessionSummaryDto[],
	now: Date = new Date(),
): SessionGroup[] {
	const buckets = new Map<SessionBucket, SessionSummaryDto[]>();
	for (const session of sessions) {
		const bucket = bucketOf(session.timestamp, now);
		const existing = buckets.get(bucket);
		if (existing) existing.push(session);
		else buckets.set(bucket, [session]);
	}
	return ORDER.flatMap((bucket) => {
		const grouped = buckets.get(bucket);
		return grouped ? [{ bucket, label: LABELS[bucket], sessions: grouped }] : [];
	});
}
