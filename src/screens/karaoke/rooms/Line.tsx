import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  CircleCheck,
  CircleDashed,
  Download,
  Ear,
  Ellipsis,
  LoaderCircle,
  MicVocal,
  TriangleAlert,
  UserRoundX,
  WifiOff,
  type LucideIcon,
} from "lucide-react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import type { RoomPerson } from "../../../ipc/types";
import { Icon, MenuOf, formatDuration, formatPercent, type MenuItem } from "../../../ui";
import { useSeconds } from "./left";
import { PEOPLE_MAX, isReady, moved } from "./people";
import type { Plan } from "./plan";
import s from "./room.module.css";

/** What the person who opened the room can do with those who are in it. */
export interface Orders {
  /** another order of the line; until it is dropped, nobody is told */
  onOrder: (order: number[], dropped: boolean) => void;
  onListen: (listens: boolean) => void;
  onPutOut: (id: number) => void;
}

/** From here on, it is not a press. */
const DRAG_PX = 8;
/** The click that comes with letting go. */
const CLICK_MS = 60;
/** What fits in the place of a long word. */
const BRIEF = 13;
/** What fits next to its icon in the smallest place. */
const SHORT = 6;

type State =
  | "here"
  | "missing"
  | "preparing"
  | "progress"
  | "checking"
  | "other"
  | "ready"
  | "listens"
  | "away"
  | "sings";

const ICONS: Record<State, LucideIcon> = {
  here: Check,
  missing: CircleDashed,
  preparing: Download,
  progress: Download,
  checking: LoaderCircle,
  other: TriangleAlert,
  ready: CircleCheck,
  listens: Ear,
  away: WifiOff,
  sings: MicVocal,
};

const progressOf = ({ copy }: RoomPerson) => (copy.kind === "preparing" ? copy.progress : null);

function stateOf(one: RoomPerson, song: boolean, sings: boolean): State {
  if (one.awayUntil !== null) return "away";
  if (sings) return "sings";
  if (one.listens) return "listens";
  if (!song) return "here";
  return progressOf(one) === null ? one.copy.kind : "progress";
}

/** The labels under the line. Whoever opened the room changes the order: with the pointer, by
 * dragging somebody; with the keyboard, in their menu. */
export function Line({
  line,
  me,
  song,
  singing,
  lost,
  plan,
  orders,
}: {
  line: RoomPerson[];
  me: number;
  /** there is one, so everybody needs it */
  song: boolean;
  /** who sings now */
  singing: number | null;
  /** this computer has no connection: how the others are is not known */
  lost: boolean;
  plan: Plan;
  /** only for who can give them */
  orders?: Orders;
}) {
  const { t } = useTranslation();
  const all = line.map((one) => one.id);
  const sings = line.filter((one) => !one.listens).length;
  return (
    <ol
      className={s.line}
      aria-label={t("karaoke.room.line.label")}
      data-crowd={line.length > PEOPLE_MAX || undefined}
    >
      {line.map((one, i) => {
        const tag = (
          <Tag
            one={one}
            turn={one.listens ? null : i + 1}
            mine={one.id === me}
            state={lost ? null : stateOf(one, song, one.id === singing)}
            menu={!!orders}
          />
        );
        const look = {
          className: s.tag,
          title: one.name,
          "data-me": one.id === me || undefined,
          "data-off": lost || (song && !isReady(one)) || undefined,
        };
        if (!orders) {
          return (
            <li key={one.id} className={s.person} style={{ gridColumn: i + 1 }}>
              <div {...look}>{tag}</div>
            </li>
          );
        }
        const move = (to: number) => orders.onOrder(moved(all, one.id, to), true);
        return (
          <Dragged
            key={one.id}
            at={i}
            id={one.id}
            all={all}
            sings={sings}
            plan={plan}
            orders={orders}
          >
            <MenuOf
              label={t("karaoke.room.line.menu", { name: one.name })}
              items={itemsFor(t, one, { at: i, sings, mine: one.id === me }, move, orders)}
            >
              {(trigger) => (
                <button type="button" {...look} {...trigger}>
                  {tag}
                </button>
              )}
            </MenuOf>
          </Dragged>
        );
      })}
    </ol>
  );
}

function itemsFor(
  t: TFunction,
  one: RoomPerson,
  { at, sings, mine }: { at: number; sings: number; mine: boolean },
  move: (to: number) => void,
  { onListen, onPutOut }: Orders,
): MenuItem[] {
  const items: MenuItem[] = [];
  if (!one.listens) {
    items.push(
      {
        label: t("karaoke.room.line.sooner"),
        icon: ArrowLeft,
        disabled: at === 0,
        onSelect: () => move(at - 1),
      },
      {
        label: t("karaoke.room.line.later"),
        icon: ArrowRight,
        disabled: at === sings - 1,
        onSelect: () => move(at + 1),
      },
    );
  }
  // Only each one says whether they sing.
  if (mine && one.listens) {
    items.push({
      label: t("karaoke.room.line.sing"),
      icon: MicVocal,
      onSelect: () => onListen(false),
    });
  } else if (mine) {
    items.push({
      label: t("karaoke.room.line.listen"),
      icon: Ear,
      hint: t("karaoke.room.line.listenHint"),
      onSelect: () => onListen(true),
    });
  } else {
    items.push({
      label: t("karaoke.room.line.putOut"),
      icon: UserRoundX,
      hint: t("karaoke.room.line.putOutHint"),
      onSelect: () => onPutOut(one.id),
    });
  }
  return items;
}

/** A place of the line that can be dragged to another one, among those who sing. */
function Dragged({
  at,
  id,
  all,
  sings,
  plan,
  orders,
  children,
}: {
  at: number;
  id: number;
  all: number[];
  sings: number;
  plan: Plan;
  orders: Orders;
  children: ReactNode;
}) {
  /** where it was pressed */
  const [from, setFrom] = useState<number | null>(null);
  const [moving, setMoving] = useState(false);
  const place = useRef<HTMLLIElement>(null);
  const dropped = useRef(-Infinity);
  const drag = useEffectEvent((e: globalThis.PointerEvent) => {
    if (!moving && Math.abs(e.clientX - (from ?? 0)) < DRAG_PX) return;
    setMoving(true);
    const start = place.current?.parentElement?.getBoundingClientRect().left ?? 0;
    const to = Math.floor((e.clientX - start) / plan.column);
    const next = Math.min(sings - 1, Math.max(0, to));
    if (next !== at) orders.onOrder(moved(all, id, next), false);
  });
  const drop = useEffectEvent((e: globalThis.PointerEvent) => {
    setFrom(null);
    if (!moving) return;
    setMoving(false);
    dropped.current = e.timeStamp;
    orders.onOrder(all, true);
  });
  // On the window: it moves in the page while it is dragged, and would lose the pointer.
  useEffect(() => {
    if (from === null) return;
    const [move, end] = [
      (e: globalThis.PointerEvent) => drag(e),
      (e: globalThis.PointerEvent) => drop(e),
    ];
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
  }, [from]);
  return (
    <li
      ref={place}
      className={s.person}
      style={{ gridColumn: at + 1 }}
      data-drags={at < sings || undefined}
      data-dragging={moving || undefined}
      onPointerDown={(e) => {
        if (e.button === 0 && at < sings) setFrom(e.clientX);
      }}
      onClickCapture={(e) => {
        if (e.timeStamp - dropped.current < CLICK_MS) e.stopPropagation();
      }}
    >
      {children}
    </li>
  );
}

/** Who it is and how they are. What is long gives way to a short word where it does not fit. */
function Tag({
  one,
  turn,
  mine,
  state,
  menu,
}: {
  one: RoomPerson;
  turn: number | null;
  mine: boolean;
  state: State | null;
  menu: boolean;
}) {
  const { t } = useTranslation();
  const seconds = useSeconds(one.awayUntil);
  const progress = progressOf(one);
  const says = {
    time: formatDuration(seconds ?? 0),
    percent: formatPercent(progress, currentLocale()),
  };
  const long = state && t(`karaoke.room.state.${state}`, says);
  const short = state && t(`karaoke.room.state.${state}Short`, says);
  return (
    <>
      <span className={s.name}>
        {turn !== null && <span className={s.number}>{turn}</span>} <b>{one.name}</b>{" "}
        {mine && <span className={s.you}>{t("karaoke.room.line.you")}</span>}
        {menu && <Icon icon={Ellipsis} size={14} className={s.more} />}
      </span>{" "}
      {state && long && short && (
        <span
          className={s.state}
          data-wide={short.length > SHORT || undefined}
          data-away={state === "away" || undefined}
        >
          <Icon icon={ICONS[state]} size={14} />
          <span className={s.long} data-brief={long.length < BRIEF || undefined}>
            {long}
          </span>
          <span className={s.short} aria-hidden="true">
            {short}
          </span>
        </span>
      )}
      {state === "progress" && (
        <span className={s.bar} style={{ "--done": progress } as CSSProperties} />
      )}
    </>
  );
}
