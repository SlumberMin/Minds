/**
 * Paper-plane fly-away + return for the send button.
 * Adapted from UI Moments' "Paper Plane" (guanmo-ai/ui-moments, MIT).
 */
export function animateSendPlane(plane: HTMLSpanElement | null): void {
	if (!plane || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
	plane.animate(
		[
			{ transform: "none", opacity: 1 },
			{ transform: "translate(-4px, 3px) rotate(8deg)", opacity: 1, offset: 0.2 },
			{ transform: "translate(70px, -46px) rotate(-14deg) scale(.5)", opacity: 0 },
		],
		{ duration: 560, easing: "cubic-bezier(.5,0,.75,0)", fill: "forwards" },
	);
	window.setTimeout(() => {
		if (!plane.isConnected) return;
		plane.animate(
			[
				{ transform: "translate(-60px, 18px) rotate(10deg) scale(.6)", opacity: 0 },
				{ transform: "none", opacity: 1 },
			],
			{ duration: 480, easing: "cubic-bezier(.2,.8,.3,1.15)", fill: "forwards" },
		);
	}, 1200);
}
