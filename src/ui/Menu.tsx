import {
  useEffect,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import { Ellipsis, type LucideIcon } from "lucide-react";
import { IconButton } from "./Button";
import { Icon } from "./Icon";
import { Tooltip } from "./Tooltip";
import s from "./Menu.module.css";

export interface MenuItem {
  label: string;
  icon: LucideIcon;
  onSelect: () => void;
  /** a second line: what will happen, or why it can't be chosen */
  hint?: string;
  /** it stays in the list, and can have the focus, so the hint can be read */
  disabled?: boolean;
}

/** What makes a button open a menu: all of it goes in the button. */
export interface MenuTrigger {
  ref: Ref<HTMLButtonElement>;
  "aria-haspopup": "menu";
  "aria-expanded": boolean;
  "aria-controls": string | undefined;
  onClick: () => void;
  onKeyDown: (e: KeyboardEvent) => void;
}

export interface MenuOfProps {
  /** accessible name of the menu */
  label: string;
  items: MenuItem[];
  /** the side of the button it lines up with. Default "start". */
  align?: "start" | "end";
  /** the button, to give it the focus */
  ref?: Ref<HTMLButtonElement>;
  /** draws the button */
  children: (trigger: MenuTrigger) => ReactNode;
}

export interface MenuProps extends Pick<MenuOfProps, "items" | "ref"> {
  /** accessible name of the button and of the menu: says of what it is */
  label: string;
  /** short text of the hint */
  tooltip: string;
  "data-testid"?: string;
}

/** Between the button and the menu, and between the menu and the edge of the window. */
const GAP = 4;
const EDGE = 8;

/** Actions behind a «⋯» button. */
export function Menu({ label, tooltip, items, ref, "data-testid": testId }: MenuProps) {
  return (
    <MenuOf label={label} items={items} align="end" ref={ref}>
      {(trigger) => (
        <Tooltip align="end" content={tooltip} hidden={trigger["aria-expanded"]}>
          <IconButton
            {...trigger}
            icon={Ellipsis}
            size="sm"
            aria-label={label}
            data-testid={testId}
          />
        </Tooltip>
      )}
    </MenuOf>
  );
}

/**
 * Actions behind any button (WAI-ARIA APG "menu button"). The arrows, Home, End and the first
 * letter move; Escape and Tab close it. The focus goes back to the button before the action runs,
 * so a dialog it opens gives it back to the same place.
 */
export function MenuOf({ label, items, align = "start", ref, children }: MenuOfProps) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  /** the item that gets the focus on opening; null while it is closed */
  const [first, setFirst] = useState<"start" | "end" | null>(null);
  const open = first !== null;
  useImperativeHandle(ref, () => button.current!, []);

  const buttons = () => [...(menu.current?.querySelectorAll("button") ?? [])];
  const focus = (at: number) => {
    const all = buttons();
    all[(at + all.length) % all.length]?.focus({ preventScroll: true });
  };
  const close = () => {
    setFirst(null);
    button.current?.focus({ preventScroll: true });
  };

  // Under the button, or over it where there is no room.
  useLayoutEffect(() => {
    if (!first || !menu.current || !button.current) return;
    const at = button.current.getBoundingClientRect();
    const { offsetHeight: height, offsetWidth: width, style } = menu.current;
    const below = at.bottom + GAP;
    const top = below + height > window.innerHeight - EDGE ? at.top - GAP - height : below;
    const left = align === "end" ? at.right - width : at.left;
    style.top = `${Math.max(EDGE, top)}px`;
    style.left = `${Math.max(EDGE, Math.min(left, window.innerWidth - EDGE - width))}px`;
    focus(first === "start" ? 0 : -1);
  }, [first, align]);

  // The action that had the focus may be gone: without it, the keyboard would do nothing here.
  const actions = items.map((item) => item.label).join("\n");
  useLayoutEffect(() => {
    if (menu.current && !menu.current.contains(document.activeElement)) focus(0);
  }, [actions]);

  useEffect(() => {
    if (!open) return;
    const inside = (e: Event) =>
      menu.current?.contains(e.target as Node) || button.current?.contains(e.target as Node);
    const leave = (e: Event) => {
      if (!inside(e)) setFirst(null);
    };
    const gone = () => setFirst(null);
    document.addEventListener("pointerdown", leave);
    // It would stay behind.
    document.addEventListener("scroll", leave, true);
    window.addEventListener("resize", gone);
    return () => {
      document.removeEventListener("pointerdown", leave);
      document.removeEventListener("scroll", leave, true);
      window.removeEventListener("resize", gone);
    };
  }, [open]);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const at = buttons().indexOf(e.target as HTMLButtonElement);
    const letter = e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey;
    if (e.key === "Tab") {
      // It goes on from the button.
      close();
      return;
    }
    // The shortcuts of the window are not for the menu.
    if (letter || ["Escape", "ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) {
      e.stopPropagation();
      if (e.key !== " ") e.preventDefault();
    }
    switch (e.key) {
      case "Escape":
        close();
        break;
      case "ArrowDown":
        focus(at + 1);
        break;
      case "ArrowUp":
        focus(at - 1);
        break;
      case "Home":
        focus(0);
        break;
      case "End":
        focus(-1);
        break;
      default: {
        if (!letter) return;
        const starts = ({ label: name }: MenuItem) =>
          name.toLowerCase().startsWith(e.key.toLowerCase());
        const next = items.findIndex((item, i) => i > at && starts(item));
        const found = next >= 0 ? next : items.findIndex(starts);
        if (found >= 0) focus(found);
      }
    }
  };

  return (
    <>
      {children({
        ref: button,
        "aria-haspopup": "menu",
        "aria-expanded": open,
        "aria-controls": open ? id : undefined,
        onClick: () => setFirst(open ? null : "start"),
        onKeyDown: (e) => {
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          setFirst(e.key === "ArrowDown" ? "start" : "end");
        },
      })}
      {open &&
        createPortal(
          <div
            ref={menu}
            id={id}
            role="menu"
            aria-label={label}
            className={s.menu}
            onKeyDown={onKeyDown}
          >
            {items.map((item) => (
              <button
                key={item.label}
                type="button"
                role="menuitem"
                tabIndex={-1}
                className={s.item}
                aria-disabled={item.disabled || undefined}
                onPointerMove={(e) => e.currentTarget.focus({ preventScroll: true })}
                onClick={() => {
                  if (item.disabled) return;
                  close();
                  item.onSelect();
                }}
              >
                <Icon icon={item.icon} size={16} />
                <span>
                  {/* The space is for whoever hears it. */}
                  {item.hint ? `${item.label} ` : item.label}
                  {item.hint && <small className={s.hint}>{item.hint}</small>}
                </span>
              </button>
            ))}
          </div>,
          document.body,
        )}
    </>
  );
}
