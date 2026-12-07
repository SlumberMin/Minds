import type { UiAnswer, UiRequest } from "@minds/runtime-contract";

interface InteractionCardProps {
	request: UiRequest;
	onAnswer: (answer: UiAnswer) => void;
}

function cancel(requestId: string): UiAnswer {
	return { kind: "cancel", requestId };
}

/**
 * Inline card for the request the runtime is currently blocked on.
 *
 * Phase 1 line A: the shape and keyboard affordances for approval / select /
 * confirm are final; text-bearing variants (input / editor / ask / form) get
 * full editing in Phase 2 (migration plan A7 / 2.5).
 */
export function InteractionCard({ request, onAnswer }: InteractionCardProps) {
	return (
		<section aria-label="需要你处理" className="glass-float rounded-xl border border-border p-3.5">
			<h3 className="text-sm font-medium">{request.title}</h3>

			{request.kind === "approval" && (
				<>
					<p className="mt-1 text-2xs text-muted-foreground">
						工具 <span className="font-mono">{request.tool}</span>
						{request.confidence === "partial" && "（未能确认是哪个工具调用）"}
					</p>
					{request.paths.length > 0 && (
						<ul className="mt-2 space-y-0.5">
							{request.paths.map((path) => (
								<li key={`${path.access}:${path.path}`} className="font-mono text-2xs">
									<span className="text-muted-foreground">
										{path.access === "write" ? "写" : "读"}
									</span>{" "}
									{path.path}
								</li>
							))}
						</ul>
					)}
					<div className="mt-3 flex flex-wrap gap-2">
						{request.choices.map((choice, index) => (
							<button
								key={choice.id}
								type="button"
								// First choice is the primary affordance in the runtime's ordering.
								className={
									index === 0
										? "rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
										: "rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
								}
								onClick={() =>
									onAnswer({ kind: "choice", requestId: request.requestId, value: choice.id })
								}
							>
								{choice.label}
							</button>
						))}
					</div>
				</>
			)}

			{request.kind === "select" && (
				<ul className="mt-2 space-y-1">
					{request.choices.map((choice) => (
						<li key={choice}>
							<button
								type="button"
								className="w-full rounded-md border border-border px-3 py-1.5 text-left text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
								onClick={() =>
									onAnswer({ kind: "choice", requestId: request.requestId, value: choice })
								}
							>
								{choice}
							</button>
						</li>
					))}
				</ul>
			)}

			{request.kind === "confirm" && (
				<div className="mt-3 flex gap-2">
					<button
						type="button"
						className="rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() => onAnswer({ kind: "confirm", requestId: request.requestId, value: true })}
					>
						确认
					</button>
					<button
						type="button"
						className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() =>
							onAnswer({ kind: "confirm", requestId: request.requestId, value: false })
						}
					>
						取消
					</button>
				</div>
			)}

			{(request.kind === "input" || request.kind === "editor") && (
				<>
					<p className="mt-2 text-2xs text-muted-foreground">文本输入卡片将在下一步支持编辑。</p>
					<button
						type="button"
						className="mt-2 rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent"
						onClick={() => onAnswer(cancel(request.requestId))}
					>
						跳过
					</button>
				</>
			)}

			{(request.kind === "ask" || request.kind === "form") && (
				<>
					<ul className="mt-2 space-y-0.5">
						{(request.kind === "ask" ? request.questions : request.fields).map((item) => (
							<li key={item} className="text-2xs text-muted-foreground">
								{item}
							</li>
						))}
					</ul>
					<button
						type="button"
						className="mt-2 rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent"
						onClick={() => onAnswer(cancel(request.requestId))}
					>
						跳过
					</button>
				</>
			)}
		</section>
	);
}
