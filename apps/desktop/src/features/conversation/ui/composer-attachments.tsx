import type { ImageRef } from "@minds/runtime-contract";
import { RotateCw, X } from "lucide-react";

export interface Attachment {
	id: number;
	file: File;
	image: ImageRef | null;
	error: string | null;
}

/** Monotonic id for an attachment; only identity matters, not the value. */
let attachmentCounter = 0;
export function nextAttachmentId(): number {
	attachmentCounter += 1;
	return attachmentCounter;
}

export function readAsDataUrl(file: File): Promise<string> {
	return new Promise((resolve, reject) => {
		const reader = new FileReader();
		reader.onload = () =>
			typeof reader.result === "string"
				? resolve(reader.result)
				: reject(new Error("无法读取这个文件。"));
		reader.onerror = () => reject(new Error("无法读取这个文件。"));
		reader.readAsDataURL(file);
	});
}

/** Pending images as pills: thumbnail, name, remove; a failed read offers retry. */
export function ComposerAttachments({
	attachments,
	onRemove,
	onRetry,
}: {
	attachments: readonly Attachment[];
	onRemove: (id: number) => void;
	onRetry: (id: number) => void;
}) {
	if (attachments.length === 0) return null;
	return (
		<ul aria-label="附件" className="mb-1.5 flex flex-wrap gap-1.5 px-1 pt-1">
			{attachments.map((entry, index) => {
				const failed = entry.error !== null;
				return (
					<li
						key={entry.id}
						className={
							failed
								? "minds-enter group flex max-w-56 items-center gap-1.5 rounded-full border border-destructive/40 bg-card py-0.5 pr-1 pl-0.5"
								: "minds-enter group flex max-w-56 items-center gap-1.5 rounded-full border border-border bg-card py-0.5 pr-1 pl-0.5 hover:bg-muted"
						}
					>
						{entry.image ? (
							<img
								src={entry.image.source}
								alt={`附件 ${index + 1}`}
								className="size-6 shrink-0 rounded-full object-cover"
							/>
						) : (
							<span
								aria-busy={!failed}
								className={
									failed
										? "size-6 shrink-0 rounded-full bg-muted"
										: "minds-skeleton size-6 shrink-0 rounded-full"
								}
							/>
						)}
						<span className="min-w-0 truncate text-2xs" title={entry.file.name}>
							{failed ? (
								<span role="alert" className="text-destructive">
									{entry.error}
								</span>
							) : entry.image ? (
								entry.file.name || `图片 ${index + 1}`
							) : (
								<span className="text-muted-foreground">读取中</span>
							)}
						</span>
						{failed && (
							<button
								type="button"
								aria-label={`重试附件 ${index + 1}`}
								className="minds-pressable flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-2xs text-destructive hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
								onClick={() => onRetry(entry.id)}
							>
								<RotateCw size={10} strokeWidth={2} aria-hidden="true" />
								重试
							</button>
						)}
						<button
							type="button"
							aria-label={`移除附件 ${index + 1}`}
							className="minds-pressable flex size-5 shrink-0 items-center justify-center rounded-full text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={() => onRemove(entry.id)}
						>
							<X size={11} strokeWidth={2} aria-hidden="true" />
						</button>
					</li>
				);
			})}
		</ul>
	);
}
