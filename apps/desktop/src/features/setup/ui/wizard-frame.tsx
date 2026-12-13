import { Button, cn } from "@minds/ui";
import { ChevronLeft } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";

const STEPS = ["AI 引擎", "模型", "回复偏好", "可选能力", "操作权限"];

interface WizardFrameProps {
	step: number;
	title: string;
	description: string;
	children: ReactNode;
	onBack?: () => void;
	actions?: ReactNode;
}

/** A single, scrollable column keeps the first and last actions reachable on short windows. */
export function WizardFrame({
	step,
	title,
	description,
	children,
	onBack,
	actions,
}: WizardFrameProps) {
	const heading = useRef<HTMLHeadingElement>(null);
	useEffect(() => {
		heading.current?.focus({ preventScroll: true });
	}, []);

	return (
		<div className="mx-auto my-auto w-full max-w-xl shrink-0">
			<ol
				className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground"
				aria-label={`第 ${step} 步，共 ${STEPS.length} 步`}
			>
				{STEPS.map((name, index) => (
					<li
						key={name}
						className={cn(
							"flex flex-1 items-center gap-3 whitespace-nowrap last:flex-none",
							step === index + 1 && "font-medium text-foreground",
						)}
						aria-current={step === index + 1 ? "step" : undefined}
					>
						{name}
						{index + 1 < STEPS.length && <span className="h-px flex-1 bg-border" aria-hidden />}
					</li>
				))}
			</ol>
			<div className="minds-enter mt-6">
				<h1
					ref={heading}
					tabIndex={-1}
					className="text-xl font-semibold tracking-tight outline-none"
				>
					{title}
				</h1>
				<p className="mt-1.5 text-sm leading-relaxed text-muted-foreground">{description}</p>
				<div className="mt-5">{children}</div>
			</div>
			{(onBack || actions) && (
				<div className="mt-6 flex flex-wrap items-center gap-2">
					{onBack && (
						<Button
							variant="ghost"
							className="text-muted-foreground"
							icon={<ChevronLeft className="size-3.5" aria-hidden />}
							onClick={onBack}
						>
							返回
						</Button>
					)}
					{actions && <div className="ml-auto flex flex-wrap gap-2">{actions}</div>}
				</div>
			)}
		</div>
	);
}

interface WizardButtonProps {
	children: ReactNode;
	onClick: () => void;
	disabled?: boolean;
	variant?: "primary" | "secondary" | "danger";
}

export function WizardButton({ variant = "primary", ...props }: WizardButtonProps) {
	return <Button variant={variant} size="lg" {...props} />;
}
