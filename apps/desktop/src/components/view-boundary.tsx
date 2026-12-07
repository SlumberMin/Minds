import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
	/** Shown above the message, so the user knows what broke. */
	title: string;
	children: ReactNode;
}

interface State {
	error: Error | null;
}

/**
 * Keeps one broken view from blanking the whole window.
 *
 * The shell around it (nav rail, header, session list) is what the user needs
 * to recover: without a boundary, a throw inside a view unmounts the entire
 * React tree and leaves an empty window with no way back.
 */
export class ViewBoundary extends Component<Props, State> {
	override state: State = { error: null };

	static getDerivedStateFromError(error: Error): State {
		return { error };
	}

	override componentDidCatch(_error: Error, _info: ErrorInfo): void {
		// Nothing to report: this app has no telemetry, and the message shown to
		// the user is what they can act on. React prints its own error to the
		// console, which is enough for a developer.
	}

	override render(): ReactNode {
		const { error } = this.state;
		if (!error) return this.props.children;
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
				<p className="text-sm">{this.props.title}</p>
				<p className="max-w-md text-2xs leading-relaxed whitespace-pre-line text-muted-foreground">
					{error.message}
				</p>
				<button
					type="button"
					className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => this.setState({ error: null })}
				>
					重试
				</button>
			</div>
		);
	}
}
