import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useState } from "react";
import { BUTTON_PRIMARY, BUTTON_SECONDARY } from "./interaction-styles";

/**
 * A login or device flow: send the user to a URL, then confirm they are done.
 *
 * The runtime is blocked on this answer, which is why it is a card and not a
 * notice. `launchUrl` is the short loopback form that survives a long query
 * string; the full URL is the one to copy.
 */
export function OpenUrlBody({
	request,
	busy,
	onAnswer,
}: {
	request: Extract<UiRequest, { kind: "open-url" }>;
	busy: boolean;
	onAnswer: (answer: UiAnswer, choiceLabel: string) => void;
}) {
	const [opened, setOpened] = useState(false);
	const target = request.launchUrl ?? request.url;

	return (
		<div className="mt-2 space-y-2 pl-8.5">
			{request.instructions && (
				<p className="text-2xs leading-relaxed text-muted-foreground">{request.instructions}</p>
			)}
			<p className="rounded-md bg-code px-2.5 py-1.5 font-mono text-2xs break-all text-muted-foreground">
				{request.url}
			</p>
			<div className="flex flex-wrap items-center justify-end gap-2">
				<button
					type="button"
					className={BUTTON_SECONDARY}
					onClick={() => void navigator.clipboard.writeText(request.url)}
				>
					复制链接
				</button>
				<button
					type="button"
					disabled={busy || !opened}
					title={opened ? undefined : "先在浏览器里完成，再告诉我"}
					className={opened ? BUTTON_PRIMARY : BUTTON_SECONDARY}
					onClick={() => onAnswer({ kind: "open-url", requestId: request.requestId }, "已完成")}
				>
					我已完成
				</button>
				<button
					type="button"
					className={opened ? BUTTON_SECONDARY : BUTTON_PRIMARY}
					onClick={() => {
						// `window.open` is what the webview allows; a bare anchor would
						// navigate the app itself away from its own UI.
						window.open(target, "_blank", "noopener,noreferrer");
						setOpened(true);
					}}
				>
					打开浏览器
				</button>
			</div>
		</div>
	);
}
