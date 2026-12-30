// The server of the rooms in the fake backend: how it is put in the Cloudflare account of the
// person, brought up to date and taken away. Nobody connects to anything.
import {
  EVT_ROOM_SERVER,
  type CommandError,
  type ErrorCode,
  type JobError,
  type RoomAccount,
  type RoomServer,
  type RoomServerStep,
} from "../types";
import type { MockClock, TimerId } from "./clock";

export interface RoomServerOptions {
  /** the one there is at the start. Default "none". */
  server?: "none" | "ready" | "outdated";
  /** The permission can be given with a button of Cloudflare. Default false: ymd is not registered
   * there, and the only way is to copy one. */
  signsIn?: boolean;
}

/** What each step takes. In `browser` it is what the person takes to agree. */
const STEP_MS: Record<Exclude<RoomServerStep, "token" | "choice">, number> = {
  browser: 2400,
  account: 500,
  address: 600,
  upload: 900,
  starting: 900,
  giving_back: 500,
};
/** What the person takes to create a permission and to copy it, once the page is open. */
const COPY_MS = 3000;

export const ROOM_ACCOUNTS: RoomAccount[] = [
  { id: "a1", name: "Ana Cantos" },
  { id: "a2", name: "Panadería La Espiga" },
  { id: "a3", name: "Colegio San Marcos" },
];
export const ROOM_SERVER = "ymd-rooms.ana-cantos.workers.dev";
/** Not a permission of anybody. */
export const MOCK_PERMISSION = `cfut_${"Example".repeat(7)}`;
const PERMISSION = /^cfut_[A-Za-z0-9_-]{41,80}$/;

const BROWSER_PAGE = "https://dash.cloudflare.com/oauth2/auth?client_id=ymd";
const TOKENS = "https://dash.cloudflare.com/profile/api-tokens";
const TOKEN_PAGE = `${TOKENS}?permissionGroupKeys=[{"key":"workers_scripts","type":"edit"}]&accountId=*&zoneId=all&name=ymd`;

interface Work {
  removes: boolean;
  byHand: boolean;
  step: RoomServerStep;
  /** the one it was asked for */
  account: string | null;
  stopped: boolean;
  timer: TimerId | null;
}

const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });

export class MockRoomServer {
  private there: { account: string; outdated: boolean } | null;
  private readonly signsIn: boolean;
  private accounts = ROOM_ACCOUNTS.slice(0, 1);
  private work: Work | null = null;
  private failed: { step: RoomServerStep; error: JobError } | null = null;
  private place: { account: RoomAccount | null; address: string | null } = NOWHERE;
  private leftover: { byHand: boolean } | null = null;
  /** what each step fails with */
  private readonly fails = new Map<RoomServerStep, ErrorCode>();
  /** the step that does not end by itself */
  private held: RoomServerStep | null = null;
  private keeps = false;

  constructor(
    private readonly host: { clock: MockClock; emit: (event: string, payload: unknown) => void },
    { server = "none", signsIn = false }: RoomServerOptions = {},
  ) {
    const [{ id: account }] = ROOM_ACCOUNTS;
    this.there = server === "none" ? null : { account, outdated: server === "outdated" };
    this.signsIn = signsIn;
  }

  // ───────────── what a test can do ─────────────

  /** What a step fails with from now on; null = it works. */
  setFails(step: RoomServerStep, code: ErrorCode | null): void {
    if (code) this.fails.set(step, code);
    else this.fails.delete(step);
  }

  /** It stays in that step until this is called with another one, or with null. */
  hold(step: RoomServerStep | null): void {
    const was = this.held;
    this.held = step;
    if (this.work && this.work.step === was && was !== step) this.enter(was);
  }

  /** The accounts that the permission is for: with several, one has to be chosen. */
  setAccounts(accounts: RoomAccount[]): void {
    this.accounts = accounts;
  }

  /** Cloudflare does not answer when a permission is given back. One that was copied is always
   * left. */
  setKeepsPermission(keeps: boolean): void {
    this.keeps = keeps;
  }

  // ───────────── the rooms ─────────────

  /** The name of the one there is. */
  get name(): string | null {
    return this.there && ROOM_SERVER;
  }

  /** A web page was opened. In that of the permissions, the person creates one and copies it. */
  opened(url: string): void {
    const { work } = this;
    if (work?.step === "token" && url === TOKEN_PAGE) this.wait(work, COPY_MS);
  }

  // ───────────── commands ─────────────

  handle(cmd: string, a: Record<string, unknown>): unknown {
    switch (cmd) {
      case "room_server":
        break;
      case "room_server_make":
        this.make((a.account as string | null | undefined) ?? null, a.byHand === true);
        return null;
      case "room_server_paste":
        this.paste(String(a.text));
        return null;
      case "room_server_remove":
        if (!this.there) throw commandError("room_server_missing", "there is no server");
        this.begin(true, null, a.byHand === true);
        return null;
      case "room_server_cancel":
        this.cancel();
        return null;
      case "room_server_forget_permission":
        this.leftover = null;
        this.tell();
        return null;
      default:
        throw commandError("unknown", `mock backend: unhandled command "${cmd}"`);
    }
    return this.status();
  }

  status(): RoomServer {
    const { work, failed, there, leftover } = this;
    const byHand = work ? work.byHand : (leftover?.byHand ?? false);
    const pages: Partial<Record<RoomServerStep, string>> = {
      browser: BROWSER_PAGE,
      token: TOKEN_PAGE,
    };
    return {
      state: work
        ? { kind: "making", step: work.step }
        : failed
          ? { kind: "failed", ...failed }
          : there
            ? { kind: "ready", name: ROOM_SERVER, outdated: there.outdated }
            : { kind: "none" },
      signsIn: this.signsIn,
      byHand,
      accounts: work?.step === "choice" ? this.accounts : [],
      ...this.place,
      page: (work ? pages[work.step] : leftover && TOKENS) ?? null,
      leftover: leftover !== null,
    };
  }

  private make(account: string | null, byHand: boolean): void {
    const { work } = this;
    if (!work || work.stopped) return this.begin(false, account, byHand);
    if (account === null) return;
    if (work.step !== "choice" || !this.accounts.some((one) => one.id === account)) {
      throw commandError("unknown", "it is not one of the accounts to choose from");
    }
    this.goesIn(account);
  }

  private paste(text: string): void {
    if (!PERMISSION.test(text.trim())) {
      throw commandError("cloudflare_permission", "it does not look like a permission");
    }
    if (this.work?.step !== "token" || this.work.stopped) {
      throw commandError("unknown", "nobody is waiting for a permission");
    }
    this.enter("account");
  }

  private cancel(): void {
    const { work } = this;
    if (!work) {
      [this.failed, this.place] = [null, NOWHERE];
      return this.tell();
    }
    if (work.stopped) return;
    work.stopped = true;
    if (work.step === "browser" || work.step === "token") this.end(null);
    else if (work.step !== "giving_back") this.enter("giving_back");
  }

  // ───────────── one step after another ─────────────

  private begin(removes: boolean, account: string | null, asked: boolean): void {
    if (this.work && !this.work.stopped) return;
    const byHand = asked || !this.signsIn;
    [this.failed, this.place] = [null, NOWHERE];
    const step = byHand ? "token" : "browser";
    this.stopWaiting();
    this.work = { removes, byHand, step, account, stopped: false, timer: null };
    this.enter(step);
  }

  private enter(step: RoomServerStep): void {
    const work = this.work!;
    work.step = step;
    this.stopWaiting();
    this.tell();
    // Until the person does something.
    if (step === "token" || step === "choice") return;
    this.wait(work, STEP_MS[step]);
  }

  private wait(work: Work, ms: number): void {
    if (this.held === work.step) return;
    this.stopWaiting();
    work.timer = this.host.clock.setTimeout(() => this.done(work), ms);
  }

  private stopWaiting(): void {
    const timer = this.work?.timer ?? null;
    if (timer !== null) this.host.clock.clearTimeout(timer);
  }

  private done(work: Work): void {
    const { step } = work;
    const code = this.fails.get(step);
    if (code && step !== "giving_back") {
      this.failed = { step, error: { code, detail: `Cloudflare: ${step} failed` } };
      // Nobody gave one yet.
      if (step === "browser" || step === "token") return this.end(null);
      return this.enter("giving_back");
    }
    switch (step) {
      case "browser":
      case "token":
        return this.enter("account");
      case "account":
        return work.removes ? this.gone() : this.choose(work.account);
      case "address":
        this.place = { ...this.place, address: ROOM_SERVER };
        return this.enter("upload");
      case "upload":
        return this.enter("starting");
      case "starting":
        this.there = { account: this.place.account!.id, outdated: false };
        return this.enter("giving_back");
      case "giving_back":
        return this.end(work.byHand || this.keeps ? { byHand: work.byHand } : this.leftover);
    }
  }

  private gone(): void {
    this.there = null;
    this.enter("giving_back");
  }

  /** The one asked for, the one where it was, the only one there is, or the one the person says. */
  private choose(asked: string | null): void {
    const known = [asked, this.there?.account].find((id) =>
      this.accounts.some((one) => one.id === id),
    );
    const [only, ...others] = this.accounts;
    if (known) this.goesIn(known);
    else if (others.length === 0) this.goesIn(only.id);
    else this.enter("choice");
  }

  private goesIn(id: string): void {
    this.place = { account: this.accounts.find((one) => one.id === id)!, address: null };
    this.enter("address");
  }

  private end(leftover: { byHand: boolean } | null): void {
    this.stopWaiting();
    this.work = null;
    this.leftover = leftover ?? this.leftover;
    if (!this.failed) this.place = NOWHERE;
    this.tell();
  }

  private tell(): void {
    this.host.emit(EVT_ROOM_SERVER, structuredClone(this.status()));
  }
}

const NOWHERE = { account: null, address: null };
