import { Button } from "@minds/ui";
import { useState } from "react";
import { isTauriHost } from "../../../bridge";
import { addCustomProvider } from "../../../bridge/settings";
import { useModelsStore } from "../../conversation/model/models-store";

/**
 * Add an OpenAI / Anthropic compatible provider. The host inserts it into
 * the engine's model config without touching anything else, and refuses a name that
 * already exists.
 */
const APIS = [
	{ value: "openai-completions", label: "OpenAI Chat" },
	{ value: "openai-responses", label: "OpenAI Responses" },
	{ value: "anthropic-messages", label: "Anthropic Messages" },
] as const;

const field =
	"minds-field w-full rounded-md border border-input bg-transparent px-2 py-1.5 text-xs placeholder:text-muted-foreground";

export function CustomProviderForm() {
	const [open, setOpen] = useState(false);
	const [name, setName] = useState("");
	const [baseUrl, setBaseUrl] = useState("");
	const [api, setApi] = useState<string>(APIS[0].value);
	const [apiKey, setApiKey] = useState("");
	const [models, setModels] = useState("");
	const [busy, setBusy] = useState(false);
	const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

	if (!isTauriHost) return null;
	if (!open) {
		return (
			<Button variant="ghost" className="mt-2" onClick={() => setOpen(true)}>
				添加自定义服务商（OpenAI / Anthropic 兼容）
			</Button>
		);
	}

	const submit = async (): Promise<void> => {
		setBusy(true);
		setMessage(null);
		try {
			await addCustomProvider({
				name: name.trim(),
				baseUrl: baseUrl.trim(),
				api,
				apiKey: apiKey.trim(),
				models: models
					.split(/[\n,]/)
					.map((m) => m.trim())
					.filter(Boolean),
			});
			setMessage({ ok: true, text: "已写入 AI 引擎的模型配置。新会话即可选用这些模型。" });
			setApiKey("");
			// Refresh the model catalog so the header picker sees the new
			// provider without restarting the app.
			void useModelsStore.getState().load();
		} catch (error) {
			setMessage({ ok: false, text: error instanceof Error ? error.message : String(error) });
		} finally {
			setBusy(false);
		}
	};

	return (
		<div className="mt-3 grid gap-2 rounded-xl border border-border p-3">
			<h3 className="text-xs font-medium">自定义服务商</h3>
			<label className="grid gap-1 text-2xs text-muted-foreground">
				名称（小写字母、数字、短横线）
				<input
					className={field}
					value={name}
					onChange={(e) => setName(e.target.value)}
					placeholder="my-gateway"
				/>
			</label>
			<label className="grid gap-1 text-2xs text-muted-foreground">
				接口格式
				<select className={field} value={api} onChange={(e) => setApi(e.target.value)}>
					{APIS.map((option) => (
						<option key={option.value} value={option.value}>
							{option.label}
						</option>
					))}
				</select>
			</label>
			<label className="grid gap-1 text-2xs text-muted-foreground">
				接口地址（Base URL）
				<input
					className={field}
					value={baseUrl}
					onChange={(e) => setBaseUrl(e.target.value)}
					placeholder="https://api.example.com/v1"
				/>
			</label>
			<label className="grid gap-1 text-2xs text-muted-foreground">
				API 密钥（也可填环境变量名）
				<input
					className={field}
					type="password"
					autoComplete="off"
					value={apiKey}
					onChange={(e) => setApiKey(e.target.value)}
					placeholder="sk-… 或 MY_API_KEY"
				/>
			</label>
			<label className="grid gap-1 text-2xs text-muted-foreground">
				模型 ID（逗号或换行分隔）
				<textarea
					className={field}
					rows={2}
					value={models}
					onChange={(e) => setModels(e.target.value)}
					placeholder="gpt-4o, claude-sonnet-4"
				/>
			</label>
			<p className="text-2xs text-muted-foreground">
				密钥写入 AI 引擎自己的模型配置（与引擎的做法一致），Minds 不另存。填环境变量名更安全。
			</p>
			{message && (
				<p
					role={message.ok ? "status" : "alert"}
					className={message.ok ? "text-2xs text-muted-foreground" : "text-2xs text-destructive"}
				>
					{message.text}
				</p>
			)}
			<div className="flex gap-2">
				<Button variant="primary" loading={busy} onClick={() => void submit()}>
					保存
				</Button>
				<Button variant="ghost" onClick={() => setOpen(false)}>
					收起
				</Button>
			</div>
		</div>
	);
}
