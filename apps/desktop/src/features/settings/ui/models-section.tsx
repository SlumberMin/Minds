import { Button } from "@minds/ui";
import { Boxes, ChevronDown, Search } from "lucide-react";
import { useMemo, useState } from "react";
import type { ModelEntry } from "../../../bridge";
import type { SettingsData } from "../model/settings-data";
import { formatTokens, modelsByProvider } from "../model/settings-model";

const PAGE_SIZE = 18;

export function ModelsSection({
	resource,
	onRetry,
}: {
	resource: SettingsData<ModelEntry[]>;
	onRetry: () => void;
}) {
	const [open, setOpen] = useState(false);

	return (
		<section className="settings-card" aria-labelledby="catalog-heading">
			<div className="settings-card-heading">
				<span className="settings-symbol">
					<Boxes size={20} strokeWidth={1.65} aria-hidden="true" />
				</span>
				<div className="min-w-0 flex-1">
					<h2 id="catalog-heading">模型目录</h2>
					<p>
						{resource.status === "ready" && resource.data.length > 0
							? `${resource.data.length} 个可用模型。当前任务的模型在工作台顶部切换。`
							: "查看模型能力，为当前任务选择合适的模型。"}
					</p>
				</div>
				<Button
					size="lg"
					variant="ghost"
					aria-expanded={open}
					aria-controls="settings-model-catalog"
					icon={
						<ChevronDown size={16} className={open ? "rotate-180" : undefined} aria-hidden="true" />
					}
					onClick={() => setOpen((value) => !value)}
				>
					{open ? "收起" : "浏览"}
				</Button>
			</div>
			<div id="settings-model-catalog" hidden={!open}>
				{open && resource.status === "ready" && <ModelCatalog models={resource.data} />}
				{open && resource.status === "loading" && (
					<p className="settings-card-note" role="status">
						正在读取模型目录…
					</p>
				)}
				{open && resource.status === "error" && (
					<div className="settings-card-note flex items-center justify-between gap-3" role="alert">
						<span className="min-w-0 break-words">暂时无法读取目录。{resource.message}</span>
						<Button size="lg" onClick={onRetry}>
							重试
						</Button>
					</div>
				)}
			</div>
		</section>
	);
}

function ModelCatalog({ models }: { models: ModelEntry[] }) {
	const groups = useMemo(() => modelsByProvider(models), [models]);
	const [query, setQuery] = useState("");
	const [provider, setProvider] = useState("");
	const [limit, setLimit] = useState(PAGE_SIZE);
	const selected = groups.some((group) => group.provider === provider) ? provider : "";
	const term = query.trim().toLowerCase();
	const matches = models.filter(
		(model) =>
			(selected === "" || model.provider === selected) &&
			`${model.name} ${model.id} ${model.provider}`.toLowerCase().includes(term),
	);

	if (models.length === 0) {
		return <p className="settings-card-note">没有可显示的模型。连接服务商后，可以回到这里查看。</p>;
	}

	return (
		<div className="pt-4">
			<div className="flex flex-wrap items-center gap-2">
				<label className="settings-search min-w-44 flex-1">
					<Search size={16} aria-hidden="true" />
					<span className="sr-only">搜索模型</span>
					<input
						type="search"
						placeholder="搜索模型…"
						value={query}
						onChange={(event) => {
							setQuery(event.target.value);
							setLimit(PAGE_SIZE);
						}}
					/>
				</label>
				<select
					className="settings-select"
					aria-label="选择模型服务商"
					value={selected}
					onChange={(event) => {
						setProvider(event.target.value);
						setLimit(PAGE_SIZE);
					}}
				>
					<option value="">所有服务商</option>
					{groups.map((group) => (
						<option key={group.provider} value={group.provider}>
							{group.provider}
						</option>
					))}
				</select>
			</div>
			{matches.length > 0 ? (
				<ul className="settings-card-list">
					{matches.slice(0, limit).map((model) => (
						<li key={model.selector} className="settings-record">
							<div className="min-w-0 flex-1">
								<p className="truncate" title={model.selector}>
									{model.name || model.id}
								</p>
								<p className="truncate text-xs text-muted-foreground">{model.provider}</p>
							</div>
							<span className="shrink-0 text-xs tabular-nums text-muted-foreground">
								{model.input.includes("image") ? "文本、图像" : "文本"}
								{model.contextWindow !== null && ` ${formatTokens(model.contextWindow)} 上下文`}
							</span>
						</li>
					))}
				</ul>
			) : (
				<p className="settings-card-note" role="status">
					没有匹配的模型。
				</p>
			)}
			{matches.length > limit && (
				<Button
					className="mt-2"
					variant="ghost"
					onClick={() => setLimit((value) => value + PAGE_SIZE)}
				>
					显示更多（还有 {matches.length - limit} 个）
				</Button>
			)}
		</div>
	);
}
