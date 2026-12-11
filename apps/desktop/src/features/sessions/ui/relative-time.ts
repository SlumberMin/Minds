/**
 * Relative time for session rows: "刚刚", "5 分钟前", "3 小时前", "昨天",
 * then a short date. The exact time stays available as a tooltip.
 */
export function relativeTime(timestamp: string, now: Date = new Date()): string | null {
	const date = new Date(timestamp);
	if (Number.isNaN(date.getTime())) return null;
	const seconds = Math.round((now.getTime() - date.getTime()) / 1000);
	if (seconds < 60) return "刚刚";
	const minutes = Math.floor(seconds / 60);
	if (minutes < 60) return `${minutes} 分钟前`;
	const hours = Math.floor(minutes / 60);
	const sameDay = date.toDateString() === now.toDateString();
	if (sameDay) return `${hours} 小时前`;
	const yesterday = new Date(now);
	yesterday.setDate(now.getDate() - 1);
	if (date.toDateString() === yesterday.toDateString()) return "昨天";
	const days = Math.floor(hours / 24);
	if (days < 7) return `${Math.max(days, 2)} 天前`;
	return date.toLocaleDateString(undefined, { month: "numeric", day: "numeric" });
}
