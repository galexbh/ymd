// How far the server of the rooms is, for whoever looks at it.
import type { RoomServer, RoomServerStep } from "../../../../ipc/types";
import type { ServerErrand } from "../../../../store/rooms";
import { LAMPS } from "../plan";

const MAKE = ["permission", "account", "address", "upload", "starting", "givingBack"] as const;
const REMOVE = ["permission", "removing", "givingBack"] as const;
export type StepName = (typeof MAKE)[number] | (typeof REMOVE)[number];
export type StepState = "done" | "now" | "failed" | "later";
export interface Step {
  name: StepName;
  state: StepState;
}

/** Which row a step of ymd is in. */
function nameOf(step: RoomServerStep, removes: boolean): StepName {
  switch (step) {
    case "browser":
    case "token":
      return "permission";
    case "account":
    case "choice":
      return removes ? "removing" : "account";
    case "giving_back":
      return "givingBack";
    default:
      return step;
  }
}

/** What the store knows of an errand. */
export interface Errand {
  errand: ServerErrand | null;
  /** Where it got to before the permission was given back, which is also done after a failure and when
   * it was canceled. */
  reached: RoomServerStep | null;
  byHand: boolean;
}

/** The steps of an errand, and how each one is. */
export function stepsOf(
  { state, leftover }: Pick<RoomServer, "state" | "leftover">,
  { errand, reached, byHand }: Errand,
): Step[] {
  const removes = errand === "remove";
  // One that was copied is not given back: whoever made it deletes it.
  const names = (removes ? REMOVE : MAKE).filter((name) => name !== "givingBack" || !byHand);
  const at = (step: RoomServerStep | null) =>
    step === null ? -1 : (names as readonly StepName[]).indexOf(nameOf(step, removes));
  const last = names.filter((name) => name !== "givingBack").length - 1;
  const stateOf = (name: StepName, i: number): StepState => {
    if (state.kind === "failed") {
      const failed = at(state.step);
      if (name === "givingBack" && failed > 0) return leftover ? "later" : "done";
      return i < failed ? "done" : i === failed ? "failed" : "later";
    }
    if (state.kind !== "making") return "done";
    if (state.step !== "giving_back") {
      const now = at(state.step);
      return i < now ? "done" : i === now ? "now" : "later";
    }
    if (name === "givingBack") return "now";
    return at(reached) === last || i < at(reached) ? "done" : "later";
  };
  return names.map((name, i) => ({ name, state: stateOf(name, i) }));
}

/** Each step on the way there lights its part of the lamps, and removing it puts them out. */
export function lampsOf(steps: Step[], removes = false): number {
  const stops = steps.findIndex((step) => step.state !== "done");
  const done = stops < 0 ? LAMPS : Math.round((LAMPS * stops) / steps.length);
  return removes ? LAMPS - done : done;
}
