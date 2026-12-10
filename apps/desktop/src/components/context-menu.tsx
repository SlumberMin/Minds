import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

/**
 * The mount point for context menus: `document.body`.
 *
 * A `position: fixed` element only escapes the document flow when no ancestor
 * has a transform, filter or `backdrop-filter` — each of those makes the
 * ancestor the containing block. The session rows carry `minds-enter`, whose
 * `fill: both` leaves a finished `transform` behind, and the sidebar carries a
 * `backdrop-filter`; a menu rendered inside them was positioned in *that
 * element's* coordinates, so a row's menu opened hundreds of pixels below the
 * click. Portaling to the body puts the menu back under the viewport, which is
 * what its coordinates — and the viewport clamp — assume.
 */
const MenuPortalContext = createContext<HTMLElement | null>(null);

/**
 * Registers the portal target. The app root calls this once; everything below
 * it can open context menus and they all land on the body.
 */
export function ContextMenuPortalProvider({ children }: { children: React.ReactNode }) {
	const [host, setHost] = useState<HTMLElement | null>(null);
	useEffect(() => {
		setHost(document.body);
	}, []);
	return <MenuPortalContext.Provider value={host}>{children}</MenuPortalContext.Provider>;
}

/**
 * The shell's own right-click menu (issue #8).
 *
 * The WebView's page menu (刷新、另存为、打印) is suppressed for the whole
 * shell; objects that have real actions — a session, a file — open this menu
 * instead. It is keyboard-operable (arrows, Home/End, Enter, Escape, and the
 * ContextMenu key / Shift+F10 which browsers deliver as `contextmenu`), and it
 * hands focus back to whatever had it when it closes.
 */
export interface MenuAction {
	label: string;
	run: () => void;
	disabled?: boolean;
}

interface OpenMenu {
	x: number;
	y: number;
	actions: MenuAction[];
	returnFocus: HTMLElement | null;
}

/** Viewport clamp so a menu opened near an edge stays on screen. */
export function clampMenu(
	x: number,
	y: number,
	size: { width: number; height: number },
	viewport: { width: number; height: number },
): { x: number; y: number } {
	return {
		x: Math.max(4, Math.min(x, viewport.width - size.width - 4)),
		y: Math.max(4, Math.min(y, viewport.height - size.height - 4)),
	};
}

export function useContextMenu() {
	const [menu, setMenu] = useState<OpenMenu | null>(null);

	const openAt = useCallback((event: React.MouseEvent, actions: MenuAction[]) => {
		event.preventDefault();
		event.stopPropagation();
		const target = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
		// A keyboard-invoked menu reports (0,0); anchor it to the element instead.
		const rect = target?.getBoundingClientRect();
		const fromKeyboard = event.clientX === 0 && event.clientY === 0 && rect;
		setMenu({
			x: fromKeyboard ? rect.left + 8 : event.clientX,
			y: fromKeyboard ? rect.bottom : event.clientY,
			actions,
			returnFocus: target,
		});
	}, []);

	const close = useCallback(() => {
		setMenu((current) => {
			current?.returnFocus?.focus();
			return null;
		});
	}, []);

	const host = useContext(MenuPortalContext);
	const element =
		menu && host ? createPortal(<ContextMenu menu={menu} onClose={close} />, host) : null;
	return { openAt, element };
}

function ContextMenu({ menu, onClose }: { menu: OpenMenu; onClose: () => void }) {
	const ref = useRef<HTMLDivElement | null>(null);
	const [position, setPosition] = useState({ x: menu.x, y: menu.y });

	useEffect(() => {
		const node = ref.current;
		if (!node) return;
		const rect = node.getBoundingClientRect();
		setPosition(
			clampMenu(menu.x, menu.y, rect, { width: window.innerWidth, height: window.innerHeight }),
		);
		node.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
	}, [menu.x, menu.y]);

	const move = (event: React.KeyboardEvent): void => {
		const items = Array.from(
			ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [],
		);
		if (items.length === 0) return;
		const index = items.indexOf(document.activeElement as HTMLButtonElement);
		const pick = (next: number) => {
			event.preventDefault();
			items[(next + items.length) % items.length]?.focus();
		};
		if (event.key === "ArrowDown") pick(index + 1);
		else if (event.key === "ArrowUp") pick(index - 1);
		else if (event.key === "Home") pick(0);
		else if (event.key === "End") pick(items.length - 1);
		else if (event.key === "Escape" || event.key === "Tab") {
			event.preventDefault();
			onClose();
		}
	};

	return (
		<>
			<div
				className="fixed inset-0 z-50"
				aria-hidden="true"
				onClick={onClose}
				onContextMenu={(event) => {
					event.preventDefault();
					onClose();
				}}
			/>
			<div
				ref={ref}
				role="menu"
				tabIndex={-1}
				className="glass-modal minds-popover-in fixed z-50 min-w-40 rounded-lg border border-border p-1 shadow-lg"
				style={{ left: position.x, top: position.y }}
				onKeyDown={move}
			>
				{menu.actions.map((action) => (
					<button
						key={action.label}
						type="button"
						role="menuitem"
						disabled={action.disabled}
						className="minds-menu-item flex w-full rounded-md px-2 py-1 text-left text-xs hover:bg-accent focus-visible:bg-accent focus-visible:outline-none disabled:opacity-40"
						onClick={() => {
							onClose();
							action.run();
						}}
					>
						{action.label}
					</button>
				))}
			</div>
		</>
	);
}
