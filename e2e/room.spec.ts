// An online room in a real browser: at each size and with larger letters, with the mouse and with
// only the keyboard, and that its picture is still. The way into it is in `rooms.spec.ts`.
import type { Page } from "@playwright/test";
import { covered, expect, mock, test, type OpenOptions } from "./fixtures";

type App = { open: (o: OpenOptions) => Promise<void> };
const T0 = new Date("2026-07-14T12:00:00");
const INVITATION = `https://ymd-rooms.ana-cantos.workers.dev/#${"sala".repeat(5)}01.${"puerta".repeat(3)}0001.${"clave".repeat(8)}012`;
const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: true });
const stage = (page: Page) => page.getByTestId("room-stage");
/** Who is in the line, from the first one that sings. */
const line = (page: Page) =>
  page
    .getByRole("list", { name: /^En la sala/ })
    .getByRole("listitem")
    .locator("b")
    .allInnerTexts();

/** With a room: of the one who is here, or of Ana. */
async function room(
  page: Page,
  app: App,
  { host = true, speed = 1, me }: { host?: boolean; speed?: number; me?: string } = {},
) {
  await page.addInitScript(
    (name) => {
      const singing = { cast: [name], known: [], characters: ["kiri"] };
      localStorage.setItem("ymd.karaokeSinging", JSON.stringify(singing));
    },
    me ?? (host ? "Ana" : "Luis"),
  );
  await app.open({ karaoke: "songs", rooms: "ready", speed });
  await page.getByTestId("nav-karaoke").click();
  await button(page, "Cantar en línea").click();
  await page.getByRole("menuitem", { name: host ? /^Crear sala/ : /^Entrar a una sala/ }).click();
  if (host) await button(page, "Crear sala").click();
  else {
    await page.getByLabel("Invitación", { exact: true }).fill(INVITATION);
    await button(page, "Entrar").click();
    await expect(() => mock(page, (be) => be.rooms.letIn())).toPass();
  }
  await expect(page.getByTestId("room")).toBeVisible();
}
/** Everybody looked for the song in what they have. */
async function looked(page: Page) {
  const people = page.getByRole("list", { name: /^En la sala/ });
  await expect(people).toContainText("Falta");
  await expect(people).not.toContainText("Comprobando");
}
/** The friends come in, and everybody has the song. */
async function song(
  page: Page,
  friends: number,
  enter: Parameters<typeof mock>[1] = (be) => void be.rooms.enter(),
) {
  for (let i = 0; i < friends; i++) await mock(page, enter);
  await button(page, "Elegir canción").click();
  await page.getByRole("button", { name: /Noche de papel/ }).click();
  await looked(page);
  for (let id = 1; id <= friends; id++) {
    await page.evaluate(`window.__YMD_MOCK__.rooms.copy(${id}, { kind: "ready" })`);
  }
  await expect(button(page, "Empezar")).toBeEnabled();
}

/** Nothing goes out of its place at the sides, and what is written on a button is whole. */
async function fits(page: Page) {
  const out = await page.evaluate(() => {
    const main =
      document.querySelector("[data-testid=room-stage]") ?? document.getElementById("main")!;
    const { left, right } = main.getBoundingClientRect();
    const all = [
      ...main.querySelectorAll<HTMLElement>("button, p, h1, h2, h3, li, input, select, ol, div"),
    ]
      .filter((el) => !el.closest(".visually-hidden, [aria-hidden=true]"))
      .filter((el) => {
        const at = el.getBoundingClientRect();
        return at.width > 0 && (at.left < left - 0.5 || at.right > right + 0.5);
      })
      .map((el) => `out: ${el.textContent}`);
    const cut = [...main.querySelectorAll<HTMLElement>("button")]
      .filter((el) => !el.closest("ol") && el.scrollWidth > el.clientWidth + 1)
      .map((el) => `cut: ${el.textContent}`);
    const wide = main.scrollWidth > main.clientWidth + 1 ? ["main"] : [];
    return [...all, ...cut, ...wide];
  });
  expect(out).toEqual([]);
}
const box = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!;

for (const [width, height, letters] of [
  [880, 560, 1],
  [1180, 760, 1],
  [1920, 1080, 1],
  [1180, 760, 1.5],
]) {
  test(`every moment fits at ${width}×${height}, letters × ${letters}`, async ({ page, app }) => {
    test.slow();
    await page.setViewportSize({ width, height });
    await page.addInitScript((size) => {
      document.addEventListener("DOMContentLoaded", () => {
        document.documentElement.style.fontSize = `${size * 100}%`;
      });
    }, letters);
    await page.clock.install({ time: T0 });
    await room(page, app);
    await fits(page);
    await song(page, 3);
    await mock(page, (be) => void be.rooms.knock());
    await expect(button(page, /^Dejar entrar a/)).toBeInViewport({ ratio: 1 });
    await fits(page);
    if (letters === 1) await expect(button(page, "Empezar")).toBeInViewport({ ratio: 1 });
    // Refused, they call again: the invitation is changed with them there.
    await button(page, /^No dejar entrar a/).click();
    await mock(page, (be) => void be.rooms.knock());
    await expect(button(page, /^Dejar entrar a/)).toBeInViewport({ ratio: 1 });
    await fits(page);
    const change = button(page, "Cambiar invitación");
    if (letters === 1) await expect(change).toBeInViewport({ ratio: 1 });
    await change.click();
    await expect(button(page, "Copiar invitación")).toBeFocused();
    await expect(button(page, "Copiar invitación")).toBeInViewport({ ratio: 1 });
    await expect(page.getByText("La invitación es nueva.")).toBeVisible();
    await fits(page);
    await mock(page, (be) => void be.rooms.knock());
    await button(page, /^Dejar entrar a/).click();
    await expect.poll(() => line(page)).toHaveLength(5);

    // As many as there can be.
    for (let i = 0; i < 3; i++) await mock(page, (be) => void be.rooms.enter());
    await mock(page, (be) => {
      for (const id of [4, 5, 6, 7]) be.rooms.copy(id, { kind: "ready" });
    });
    await expect(button(page, "Empezar")).toBeEnabled();
    await expect.poll(() => line(page)).toHaveLength(8);
    await fits(page);
    if (letters === 1) await expect(button(page, "Empezar")).toBeInViewport({ ratio: 1 });

    // The own turn.
    await button(page, "Empezar").click();
    await expect(page.getByRole("group", { name: "Te toca" })).toBeInViewport({ ratio: 1 });
    await fits(page);
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000);
    await button(page, "Empezar").click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    for (const ms of [300, 1800, 4000]) await page.clock.runFor(ms);
    await expect(stage(page)).toHaveAttribute("data-phase", "playing");
    await fits(page);
    await read(page);
    // What is said of a network that stands still moves nothing.
    const words = await box(page, "sing-line");
    await mock(page, (be) => be.rooms.setUnheard(true));
    await expect(stage(page).locator("footer").getByText("Quizá no te oyen")).toBeVisible();
    await fits(page);
    expect(await box(page, "sing-line")).toEqual(words);
    await mock(page, (be) => be.rooms.setUnheard(false));
    // Somebody leaves and another one calls: neither the notes nor the lyrics move.
    const before = await box(page, "notes");
    await mock(page, (be) => {
      be.rooms.leave(7);
      be.rooms.knock({ name: "Luis Alejandro", character: null, sings: ["perfect"] });
    });
    const caller = page.getByTestId("room-caller").getByText("Luis Alejandro quiere entrar");
    await expect(caller).toBeVisible();
    if (letters === 1)
      expect(await caller.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    await page.clock.runFor(100);
    expect(await box(page, "notes")).toEqual(before);
    await expect(button(page, /^No dejar entrar a/)).toBeInViewport({ ratio: 1 });
    await fits(page);
    await button(page, /^No dejar entrar a/).click();
    await page.clock.runFor(300);
    await expect(page.getByTestId("room-caller")).toBeHidden();

    // Somebody else's.
    await page.keyboard.press("Escape");
    await page.clock.runFor(100);
    await expect(page.getByRole("group", { name: "Pausa" })).toBeInViewport({ ratio: 1 });
    await button(page, "Dejar mi turno").click();
    await page.clock.runFor(1500);
    await expect(page.getByRole("group", { name: "Le toca a Luis" })).toBeInViewport({ ratio: 1 });
    await fits(page);
    await mock(page, (be) => be.rooms.begin());
    for (const ms of [500, 5000]) await page.clock.runFor(ms);
    await expect(stage(page)).toHaveAttribute("data-phase", "playing");
    await fits(page);
    await read(page);

    // The results of those who sang.
    for (let i = 0; i < 6; i++) {
      await mock(page, (be) => {
        be.rooms.begin();
        be.rooms.finish();
      });
      await page.clock.runFor(1200);
    }
    const results = page.getByRole("group", { name: "Resultados" });
    await expect(results).toBeInViewport({ ratio: 1 });
    await expect(results.getByRole("listitem")).toHaveCount(6);
    await expect(button(page, "Otra canción")).toBeInViewport({ ratio: 1 });
    await fits(page);
  });
}

/** What is sung is in sight, under the stage, and nothing is over it however long it is. */
async function read(page: Page) {
  const sync = page.getByRole("group", { name: "Momento de la letra" });
  await expect(sync).toBeInViewport({ ratio: 1 });
  const room = await page.getByTestId("sing-next").evaluate((el) => {
    const lines = el.parentElement!;
    const { right } = lines.getBoundingClientRect();
    return right - parseFloat(getComputedStyle(lines).paddingInlineEnd);
  });
  expect(room).toBeLessThanOrEqual((await sync.boundingBox())!.x + 0.5);
  const [scene, words] = [await box(page, "stage"), await box(page, "sing-line")];
  expect(scene.y + scene.height).toBeLessThanOrEqual(words.y);
  await expect(page.getByTestId("sing-line")).toBeInViewport({ ratio: 1 });
  await expect(page.getByTestId("notes")).toBeInViewport({ ratio: 1 });
}

for (const [width, height] of [
  [880, 560],
  [1180, 760],
]) {
  test(`two have their whole names, and an error covers no button, at ${width}×${height}`, async ({
    page,
    app,
  }) => {
    await page.setViewportSize({ width, height });
    await room(page, app, { me: "Ana Quetzal" });
    await song(page, 1, (be) => {
      be.rooms.enter({ name: "Beto Guacamaya", character: null, sings: ["perfect"] });
    });
    const names = page.getByRole("list", { name: /^En la sala/ }).locator("b");
    await expect(names).toHaveText(["Ana Quetzal", "Beto Guacamaya"]);
    const cut = (all: Element[]) => all.map((el) => el.scrollWidth - el.clientWidth);
    expect(await names.evaluateAll(cut)).toEqual([0, 0]);

    await mock(page, (be) => be.rooms.setOrdersFail("unknown"));
    await button(page, "Empezar").click();
    await expect(page.getByText("No se pudo", { exact: true })).toBeVisible();
    // Whoever presses something gets to it.
    const under = await page.locator("#main").evaluate((main) =>
      [...main.querySelectorAll("button, input, select")]
        .filter((el) => {
          const { x, y, width, height } = el.getBoundingClientRect();
          const hit = document.elementFromPoint(x + width / 2, y + height / 2);
          return !hit || !(main.contains(hit) || el.contains(hit));
        })
        .map((el) => el.textContent || el.getAttribute("aria-label")),
    );
    expect(under).toEqual([]);
  });
}

test("eight say how they are with whole words, in the smallest window", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app);
  await song(page, 6);
  await mock(page, (be) => {
    be.rooms.enter();
    be.rooms.listens(2, true);
  });
  const people = page.getByRole("list", { name: /^En la sala/ });
  await expect(people.getByText("Escucha", { exact: true })).toBeVisible();
  await expect(people.getByText("Falta", { exact: true })).toBeVisible();
  const cut = await people.locator("li").evaluateAll((all) =>
    all.flatMap((one) => {
      const { right } = one.querySelector("button, div")!.getBoundingClientRect();
      const words = [...one.querySelectorAll("[aria-hidden]")].filter((el) => el.textContent);
      return words
        .filter((el) => el.getBoundingClientRect().right > right - 2)
        .map((el) => el.textContent);
    }),
  );
  expect(cut).toEqual([]);
});

test("those who the server lost fit next to eight others, in the smallest window", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app, { host: false });
  await mock(page, (be) => {
    be.rooms.hostSong();
    for (let i = 0; i < 5; i++) be.rooms.enter();
    const { people } = be.snapshot().rooms.room;
    const lost = ["Marisol", "Eva", "Rafa", "Tere", "Paco", "Lola", "Iker"].map((name, i) => ({
      ...people[0],
      ...{ id: 256 + i, name, awayUntil: Date.now() + 100_000 },
    }));
    const turns = lost.map(({ id, name }) => ({
      ...{ turn: id, who: id, name, character: null, state: "next", score: null },
    }));
    be.rooms.finds({ people: [...people, ...lost], turns, playing: true });
  });
  const cards = page.getByRole("list", { name: /^En la sala/ }).getByRole("listitem");
  await expect(cards).toHaveCount(15);
  await expect(cards.first()).toContainText("Sin conexión");
  await fits(page);
  const seen = await cards.evaluateAll((all) =>
    all.slice(0, 7).map((one) => {
      const right = one.firstElementChild!.getBoundingClientRect().right;
      const [name, time] = ["b", "[aria-hidden]:not(svg)"].map((el) => one.querySelector(el)!);
      const at = time.getBoundingClientRect();
      // Only of a long name something is missing, and never of how long they are waited for.
      const whole = name.scrollWidth <= name.clientWidth || name.textContent.length > 5;
      return whole && at.width > 15 && at.right <= right;
    }),
  );
  expect(seen).toEqual(Array(7).fill(true));
});

test("in English too, what is under the stage is one line with eight", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app);
  await song(page, 7);
  await page.getByTestId("nav-settings").click();
  await page.getByTestId("settings-tab-language").click();
  await page.getByRole("radio", { name: "English" }).click();
  await page.getByTestId("nav-karaoke").click();
  await button(page, "Back to the room").click();
  await button(page, "Start").click();
  await expect(page.getByRole("group", { name: "Your turn" })).toBeVisible();
  await button(page, "Start").click();
  await expect(stage(page)).toHaveAttribute("data-phase", "playing");
  const foot = stage(page).locator("footer");
  const rows = () =>
    foot.evaluate((el) => {
      const all = [...el.children].map((one) => one.getBoundingClientRect());
      return all.filter((one) => one.top >= all[0].bottom).length;
    });
  await expect(foot.getByText("They hear you")).toBeVisible();
  expect(await rows()).toBe(0);
  await mock(page, (be) => be.rooms.setUnheard(true));
  await expect(foot.getByText("They may not hear you")).toBeVisible();
  expect(await rows()).toBe(0);
});

test("the order is changed by dragging somebody", async ({ page, app }) => {
  await room(page, app);
  await song(page, 3);
  expect(await line(page)).toEqual(["Ana", "Luis", "Sam", "Noa"]);
  const tag = (name: string) => button(page, new RegExp(`\\b${name}\\b`));
  const [from, to] = [(await tag("Noa").boundingBox())!, (await tag("Ana").boundingBox())!];
  await page.mouse.move(from.x + 40, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(to.x + 40, to.y + 20, { steps: 12 });
  await page.mouse.up();
  await expect.poll(() => line(page)).toEqual(["Noa", "Ana", "Luis", "Sam"]);
  // Letting go is not a press.
  await expect(page.getByRole("menu")).toBeHidden();
  await expect(page.getByText(/^Abre Noa y sigue Ana/)).toBeVisible();
  await tag("Noa").click();
  await expect(page.getByRole("menu")).toBeVisible();
});

test("with only the keyboard: inviting, letting in, the order, the song and beginning", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app);
  const reach = async (name: string | RegExp) => {
    const there = button(page, name);
    for (let i = 0; i < 30; i++) {
      expect(await covered(page)).toBeNull();
      if (await there.evaluate((el) => el === document.activeElement)) return;
      await page.keyboard.press("Tab");
    }
    await expect(there).toBeFocused();
  };
  await reach("Copiar invitación");
  await mock(page, (be) => {
    be.rooms.enter();
    be.rooms.knock();
  });
  await reach("Dejar entrar a Sam");
  await page.keyboard.press("Enter");
  await expect.poll(() => line(page)).toEqual(["Ana", "Luis", "Sam"]);
  // The keyboard stays where it was: under the door.
  await expect(button(page, "Copiar invitación")).toBeFocused();
  await reach("Elegir canción");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Elegir la canción" })).toBeVisible();
  await page.keyboard.press("Enter");
  await looked(page);
  await mock(page, (be) => [1, 2].forEach((id) => be.rooms.copy(id, { kind: "ready" })));
  await expect(button(page, "Empezar")).toBeEnabled();
  await page.keyboard.press("Shift+Tab");
  await reach(/\bLuis\b/);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Cantar antes" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => line(page)).toEqual(["Luis", "Ana", "Sam"]);
  await expect(button(page, /\bLuis\b/)).toBeFocused();
  await reach("Empezar");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("group", { name: "Le toca a Luis" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("group", { name: "¿Cerrar la sala?" })).toBeVisible();
});

test("the noise of the own microphone is chosen with the keyboard, next to who hears it", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app);
  const noise = page.getByRole("switch", { name: /^Reducir ruido/ });
  const mute = page.getByRole("switch", { name: /^Que no me oigan/ });
  await expect(noise).toBeChecked();
  const [left, right] = [(await noise.boundingBox())!, (await mute.boundingBox())!];
  expect(Math.abs(left.y - right.y)).toBeLessThanOrEqual(1);
  expect(left.x + left.width).toBeLessThan(right.x);
  await button(page, "Probar").focus();
  await page.keyboard.press("Enter");
  const level = page.getByRole("meter", { name: "Qué tan fuerte te oye" });
  await expect(level).toBeVisible();
  const clean = () => mock(page, (be) => be.snapshot().karaoke.clean);
  await expect.poll(clean).toBe(true);
  await fits(page);
  await noise.focus();
  await page.keyboard.press("Space");
  await expect(noise).not.toBeChecked();
  await expect(noise).toBeFocused();
  await expect.poll(clean).toBe(false);
  await expect(level).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(mute).toBeFocused();
  // Whoever only listens has nothing to choose.
  await page
    .getByRole("combobox", { name: "Micrófono" })
    .selectOption({ label: "Sin micrófono, solo escucho" });
  await expect(page.getByRole("switch")).toHaveCount(0);
  await fits(page);
});

test("what others wrote does not push anything out", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await room(page, app, { host: false });
  await mock(page, (be) => {
    const [name, title] = ["Wwwwwwwwwwwwwwwwwwwwwwww", "Rindfleischetikettierung".repeat(6)];
    for (let i = 0; i < 5; i++) be.rooms.enter({ name, character: null, sings: ["perfect"] });
    be.rooms.hostSong(title);
  });
  await expect(button(page, "Descargar y preparar")).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole("list", { name: /^En la sala/ }).getByRole("listitem")).toHaveCount(
    8,
  );
  await fits(page);
});

test("a guest gets the song, and hears who sings", async ({ page, app }) => {
  await room(page, app, { host: false, speed: 20 });
  await expect(page.getByRole("heading", { level: 1, name: "La sala de Ana" })).toBeVisible();
  await mock(page, (be) => be.rooms.hostSong());
  await button(page, "Descargar y preparar").click();
  const mine = page.getByRole("listitem").filter({ hasText: "Luis" });
  await expect(mine).toContainText("Preparando");
  await expect(mine).toContainText("Canción lista", { timeout: 20_000 });
  await mock(page, (be) => {
    be.rooms.hostTurns([0, 1]);
    be.rooms.hostStart();
  });
  await expect(page.getByRole("group", { name: "Le toca a Ana" })).toBeVisible();
  await expect(button(page, "Saltar su turno")).toBeHidden();
  await mock(page, (be) => be.rooms.begin());
  await expect(page.getByTestId("sing-line")).toBeVisible();
  await expect(page.getByRole("slider", { name: "Voz de Ana" })).toBeVisible();
});

test("the X asks what to do with the own room, also over the stage", async ({ page, app }) => {
  await room(page, app);
  await song(page, 1);
  await button(page, "Empezar").click();
  await expect(stage(page)).toBeVisible();
  const x = () => mock(page, (be) => void be.simulateWindowClose());
  const question = page.getByRole("dialog", { name: "¿Cerrar también tu sala?" });
  await x();
  await expect(question).toBeVisible();
  // The keys are of the question, and not of the stage behind it.
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(stage(page)).toBeVisible();
  await x();
  await question.getByRole("button", { name: "Dejarla abierta" }).press("Enter");
  await expect(question).toBeHidden();
  await expect(stage(page)).toBeVisible();
  await x();
  await question.getByRole("button", { name: "Cerrar la sala" }).click();
  await expect(question).toBeHidden();
  await expect(stage(page)).toBeHidden();
  await expect(button(page, "Cantar en línea")).toBeVisible();
});

test("the wings are still while nothing happens", async ({ page, app }) => {
  await page.addInitScript(() => {
    const counts = { frames: 0, timers: 0 };
    Object.assign(window, { __counts: counts });
    const { requestAnimationFrame: frame, setTimeout: later, setInterval: often } = window;
    window.requestAnimationFrame = (draw) =>
      frame.call(window, (at) => {
        counts.frames++;
        draw(at);
      });
    // Those of the mock are what the others do.
    const counted = (start: typeof setTimeout) =>
      ((does: () => void, ms?: number) => {
        const others = new Error().stack!.includes("/ipc/mock/");
        const fires = () => {
          if (!others) counts.timers++;
          does();
        };
        return start.call(window, fires, ms);
      }) as typeof setTimeout;
    window.setTimeout = counted(later);
    window.setInterval = counted(often as typeof setTimeout) as unknown as typeof setInterval;
    Object.assign(window, { __later: later });
  });
  await room(page, app);
  await song(page, 7);
  const during = (ms: number) =>
    page.evaluate(async (ms) => {
      const { __counts: counts, __later: later } = window as unknown as {
        __counts: { frames: number; timers: number };
        __later: typeof setTimeout;
      };
      const before = { ...counts };
      await new Promise((done) => later.call(window, done, ms));
      return { frames: counts.frames - before.frames, timers: counts.timers - before.timers };
    }, ms);
  // The last lamp is lit, once.
  await expect.poll(async () => (await during(400)).frames).toBe(0);
  expect(await during(2500)).toEqual({ frames: 0, timers: 0 });
  await mock(page, (be) => be.rooms.leave(7));
  expect((await during(400)).frames).toBeGreaterThan(3);
  expect((await during(1000)).frames).toBe(0);
});

for (const still of [false, true]) {
  test(`somebody comes in ${still ? "at once with reduced motion" : "little by little"}`, async ({
    page,
    app,
  }) => {
    if (still) await page.emulateMedia({ reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await room(page, app);
    await mock(page, (be) => void be.rooms.enter());
    await expect(page.getByRole("list", { name: /^En la sala/ }).getByRole("listitem")).toHaveCount(
      2,
    );
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1500);
    const picture = async () => {
      const at = await box(page, "wings");
      // Without the labels, that come at once.
      return (await page.screenshot({ clip: { ...at, height: at.height * 0.7 } })).toString(
        "base64",
      );
    };
    const two = await picture();
    await mock(page, (be) => {
      be.rooms.enter({ name: "Eva", character: { id: "kiri", version: 0 }, sings: ["perfect"] });
    });
    await page.clock.runFor(60);
    const first = await picture();
    await page.clock.runFor(1000);
    const last = await picture();
    expect(last).not.toBe(two);
    if (still) expect(first).toBe(last);
    else expect(first).not.toBe(last);
  });
}
