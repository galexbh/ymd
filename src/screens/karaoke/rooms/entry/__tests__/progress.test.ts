import { describe, expect, it } from "vitest";
import type { RoomServerState, RoomServerStep } from "../../../../../ipc/types";
import { lampsOf, stepsOf, type Errand } from "../progress";

const making = (step: RoomServerStep) => ({ kind: "making", step }) as const;
const failed = (step: RoomServerStep) =>
  ({ kind: "failed", step, error: { code: "cloudflare_failed", detail: "" } }) as const;
const short = { done: "+", now: ">", failed: "x", later: "." };

function read(state: RoomServerState, errand: Partial<Errand> = {}, leftover = false) {
  const all: Errand = { errand: "make", reached: null, byHand: false, ...errand };
  const steps = stepsOf({ state, leftover }, all);
  const lamps = lampsOf(steps, all.errand === "remove");
  return `${steps.map((step) => short[step.state]).join("")} ${lamps}`;
}

describe("how far the server is", () => {
  it("goes one step at a time, and each one lights a lamp", () => {
    expect(read(making("browser"))).toBe(">..... 0");
    expect(read(making("choice"))).toBe("+>.... 1");
    expect(read(making("upload"))).toBe("+++>.. 3");
    expect(read(making("giving_back"), { reached: "starting" })).toBe("+++++> 5");
    expect(read({ kind: "ready", name: "x", outdated: false })).toBe("++++++ 6");
  });

  it("what it did not get to is not done while the permission is given back", () => {
    expect(read(making("giving_back"), { reached: "upload" })).toBe("+++..> 3");
  });

  it("the permission was given back if there was one, and it is not left", () => {
    expect(read(failed("upload"))).toBe("+++x.+ 3");
    expect(read(failed("upload"), {}, true)).toBe("+++x.. 3");
    expect(read(failed("browser"))).toBe("x..... 0");
  });

  it("one that was copied is not given back", () => {
    const byHand = { byHand: true, reached: "starting" } as const;
    expect(read(making("token"), byHand)).toBe(">.... 0");
    expect(read(making("giving_back"), byHand)).toBe("+++++ 6");
  });

  it("removing it is shorter, and puts the lamps out", () => {
    const errand = { errand: "remove" } as const;
    expect(read(making("account"), errand)).toBe("+>. 4");
    expect(read(making("giving_back"), { ...errand, reached: "account" })).toBe("++> 2");
    expect(read(failed("account"), errand)).toBe("+x+ 4");
  });
});
