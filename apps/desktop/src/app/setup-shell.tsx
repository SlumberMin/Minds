import { lazy, Suspense, useEffect, useState } from "react";
import { tourSeen } from "../features/onboarding/model/tour-state";
import { installCommand } from "../features/setup/model/wizard-state";
import { useWizardStore } from "../features/setup/model/wizard-store";

const SetupWizard = lazy(async () => {
	const module = await import("../features/setup/ui/setup-wizard");
	return { default: module.SetupWizard };
});

const WelcomeTour = lazy(async () => {
	const module = await import("../features/onboarding/ui/welcome-tour");
	return { default: module.WelcomeTour };
});

/** Setup wizard shell with tour. Split out to isolate wizard subscriptions. */
export function SetupShell() {
	const state = useWizardStore();
	const runDetection = useWizardStore((store) => store.runDetection);
	const [touring, setTouring] = useState(() => !tourSeen());
	const detecting = state.step === "detecting" && !touring;

	useEffect(() => {
		if (!detecting) return;
		void runDetection();
	}, [detecting, runDetection]);

	if (touring) {
		return (
			<Suspense fallback={<div className="flex flex-1 items-center justify-center">加载中…</div>}>
				<WelcomeTour onDone={() => setTouring(false)} />
			</Suspense>
		);
	}
	return (
		<Suspense fallback={<div className="flex flex-1 items-center justify-center">加载中…</div>}>
			<SetupWizard
				state={state}
				platform={state.platform}
				installCommandFor={installCommand}
				onRetryDetection={() => void runDetection()}
				onBeginDownload={state.beginDownload}
				onAcceptInstalled={state.acceptInstalled}
				onCopyCommand={state.copyInstallCommand}
				onProviderContinue={state.resolveProvider}
				onNextOptional={state.advanceOptional}
				onChooseMode={state.setApprovalMode}
				onFinish={state.finish}
				onBack={state.goBack}
				onRetry={state.retry}
			/>
		</Suspense>
	);
}
