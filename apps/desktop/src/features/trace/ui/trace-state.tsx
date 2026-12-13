import { Button } from "@minds/ui";
import { useEffect, useState } from "react";

export function Reading({ label }: { label: string }) {
	const [slow, setSlow] = useState(false);
	useEffect(() => {
		const timer = setTimeout(() => setSlow(true), 15_000);
		return () => clearTimeout(timer);
	}, []);
	return (
		<p role="status" aria-busy="true" className="trace-message">
			{slow ? "读取时间较长，请稍候…" : label}
		</p>
	);
}

export function ReadError({
	label,
	error,
	retry,
}: {
	label: string;
	error: string;
	retry: () => void;
}) {
	return (
		<div role="alert" className="trace-message">
			<p className="text-destructive">{label}</p>
			<details>
				<summary>查看错误详情</summary>
				<pre>{error}</pre>
			</details>
			<Button onClick={retry}>重新读取</Button>
		</div>
	);
}
