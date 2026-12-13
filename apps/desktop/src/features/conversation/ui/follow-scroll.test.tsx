import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { FollowScroll } from "./follow-scroll";
import { useDisclosure } from "./transcript-disclosure";

function Activity() {
	const [open, toggle] = useDisclosure("test");
	return (
		<button type="button" aria-expanded={open} onClick={toggle}>
			活动详情
		</button>
	);
}

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

afterEach(() => {
	vi.unstubAllGlobals();
	vi.restoreAllMocks();
});

it("follows resizes until the reader scrolls away, resumes manually or by button and resets per session", async () => {
	// happy-dom has no layout. Drive the same resize callbacks for a growing
	// answer, an opened disclosure and a change to the viewport height.
	const observed = new Map<Element, () => void>();
	vi.stubGlobal(
		"ResizeObserver",
		class implements ResizeObserver {
			constructor(private notify: ResizeObserverCallback) {}
			observe(element: Element) {
				observed.set(element, () => this.notify([], this));
			}
			unobserve(element: Element) {
				observed.delete(element);
			}
			disconnect() {
				observed.clear();
			}
		},
	);
	let height = 1000;
	let view = 400;
	vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(() => height);
	vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => view);

	const host = document.createElement("div");
	const root = createRoot(host);
	const render = (session: string) =>
		act(() =>
			root.render(
				<FollowScroll key={session}>
					<Activity />
					<p>回复</p>
				</FollowScroll>,
			),
		);
	await render("one");
	const viewport = host.querySelector<HTMLElement>(".overflow-y-auto");
	const content = viewport?.firstElementChild;
	if (!viewport || !content) throw new Error("missing viewport");
	const jump = () => host.querySelector<HTMLButtonElement>('button[aria-label="回到最新"]');
	const scroll = (top: number) =>
		act(() => {
			viewport.scrollTop = top;
			viewport.dispatchEvent(new Event("scroll"));
		});
	const grow = () =>
		act(() => {
			height += 350;
			observed.get(content)?.();
		});
	expect(viewport.scrollTop).toBe(600);
	await grow();
	expect(viewport.scrollTop).toBe(950);

	const details = host.querySelector<HTMLButtonElement>("button[aria-expanded]");
	await act(() => details?.click());
	await grow();
	expect(viewport.scrollTop).toBe(950);
	expect(jump()).not.toBeNull();
	await act(() => jump()?.click());
	expect(viewport.scrollTop).toBe(height - view);
	await act(() => details?.click());
	await grow();
	expect(viewport.scrollTop).toBe(height - view);

	await scroll(280);
	await grow();
	expect(viewport.scrollTop).toBe(280);
	expect(jump()).not.toBeNull();
	await scroll(height - view);
	expect(jump()).toBeNull();
	await grow();
	expect(viewport.scrollTop).toBe(height - view);

	await scroll(200);
	await act(() => jump()?.click());
	expect(jump()).toBeNull();
	expect(viewport.scrollTop).toBe(height - view);
	view = 260;
	await act(() => observed.get(viewport)?.());
	expect(viewport.scrollTop).toBe(height - view);

	// Resize beats the scroll event in this frame. The reader still wins.
	viewport.scrollTop = 100;
	await grow();
	expect(viewport.scrollTop).toBe(100);
	expect(jump()).not.toBeNull();
	await render("two");
	expect(host.querySelector(".overflow-y-auto")?.scrollTop).toBe(height - view);
	expect(jump()).toBeNull();
	expect(observed.has(content)).toBe(false);
	await act(() => root.unmount());
	expect(observed.size).toBe(0);
});
