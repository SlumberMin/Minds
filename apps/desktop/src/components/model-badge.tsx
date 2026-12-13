/**
 * The model this session is using.
 *
 * In the header rather than buried in settings: which model answered a question
 * is the one piece of context a person needs while reading a reply, and a session
 * can change it with a slash command mid-conversation.
 */
export function ModelBadge({
	model,
}: {
	model: { provider: string; modelId: string; modelName: string } | null;
}) {
	if (!model) return null;
	return (
		<span
			className="block min-w-0 max-w-48 truncate rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground"
			title={`${model.modelName || model.modelId} · ${model.provider} / ${model.modelId}`}
		>
			{model.modelName || model.modelId}
		</span>
	);
}
