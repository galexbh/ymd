import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import { useJobs } from "../../../store/jobs";
import { formatClock, isLaterDay, nextOccurrence } from "../schedule";

const VIDEO = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

describe("Cola → Programar inicio", () => {
  it("schedules the next occurrence, shows the banner and «Empezar ahora» clears it", async () => {
    // the control reads the wall clock: keep the simulated one in step
    const { be, user, tick } = await renderApp({ route: "queue", startTime: Date.now() });
    const button = screen.getByRole("button", { name: "Programar inicio" });
    expect(button).toBeDisabled();
    expect(screen.queryByTestId("queue-schedule-banner")).toBeNull();

    await user.type(screen.getByLabelText("Hora de inicio"), "23:30");
    expect(button).toBeEnabled();
    const expected = nextOccurrence("23:30", new Date())!;
    await user.click(button);
    await tick(0);

    const [call] = calls(be, "queue_schedule");
    const sent = new Date(String(call.args?.at));
    expect(sent.getTime()).toBe(expected.getTime());
    expect(be.snapshot().queueStartAt).not.toBeNull();

    const banner = await screen.findByTestId("queue-schedule-banner");
    const title = isLaterDay(expected, new Date())
      ? `La cola empieza mañana a las ${formatClock(expected)}`
      : `La cola empieza a las ${formatClock(expected)}`;
    expect(within(banner).getByText(title)).toBeInTheDocument();
    expect(within(banner).getByText(/Lo que esté en cola espera hasta esa hora/)).toBeVisible();

    // queued jobs just stay queued
    await act(async () => {
      await api.enqueue({
        url: VIDEO,
        presetId: "mp4-1080",
        playlistItems: null,
        outputDir: null,
        videoPassword: null,
        twofactor: null,
        clip: null,
        album: null,
        title: null,
        thumbnail: null,
      });
    });
    await tick(5_000);
    expect(be.snapshot().jobs[0].stage).toBe("queued");

    await user.click(within(banner).getByRole("button", { name: "Empezar ahora" }));
    await tick(0);
    expect(screen.queryByTestId("queue-schedule-banner")).toBeNull();
    expect(be.snapshot().queueStartAt).toBeNull();
    expect(be.snapshot().jobs[0].stage).toBe("downloading");
  });

  it("a schedule set elsewhere shows up through the event; «Empezar ahora» is its only action", async () => {
    const { be, user, tick } = await renderApp({ route: "queue" });
    await act(async () => {
      await api.queueSchedule(new Date(be.clock.now() + 3_600_000).toISOString());
    });
    await tick(0);
    const banner = await screen.findByTestId("queue-schedule-banner");
    expect(
      within(banner)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Empezar ahora"]);
    await user.click(within(banner).getByRole("button", { name: "Empezar ahora" }));
    await tick(0);
    expect(screen.queryByTestId("queue-schedule-banner")).toBeNull();
    expect(be.snapshot().queueStartAt).toBeNull();
  });
});

describe("Cola → pausar y reanudar", () => {
  const enqueue = (n: number) =>
    act(async () => {
      for (let i = 1; i <= n; i++) {
        await api.enqueue({
          url: `${VIDEO}${i}`,
          presetId: "mp4-1080",
          playlistItems: null,
          outputDir: null,
          videoPassword: null,
          twofactor: null,
          clip: null,
          album: null,
          title: `Video ${i}`,
          thumbnail: null,
        });
      }
    });
  const row = (title: string) => screen.getByText(title).closest("li")!;
  const button = (name: string | RegExp) => screen.queryByRole("button", { name });

  it("pauses one download, which stays with its bar and goes on from there", async () => {
    const { be, user, tick } = await renderApp({
      route: "queue",
      settings: { language: "es", concurrency: 1 },
    });
    await enqueue(2);
    await tick(1_000);
    const before = be.snapshot().jobs[0];
    expect(before.downloadedBytes).toBeGreaterThan(0);

    await user.click(button("Pausar Video 1")!);
    await tick(0);
    expect(calls(be, "jobs_pause")[0].args).toEqual({ ids: [before.id] });
    expect(row("Video 1")).toHaveAttribute("data-stage", "paused");
    expect(within(row("Video 1")).getByRole("progressbar")).toBeInTheDocument();
    // the free slot goes to the next one
    expect(row("Video 2")).toHaveAttribute("data-stage", "downloading");
    await tick(2_000);
    expect(be.snapshot().jobs[0].downloadedBytes).toBe(before.downloadedBytes);

    // waits for its turn at the front, with its bar
    await user.click(button("Reanudar Video 1")!);
    await tick(0);
    expect(row("Video 1")).toHaveAttribute("data-stage", "queued");
    expect(within(row("Video 1")).getByRole("progressbar")).toBeInTheDocument();
    await user.click(button("Pausar Video 2")!);
    await tick(250);
    const [first] = be.snapshot().jobs;
    expect(first.stage).toBe("downloading");
    expect(first.downloadedBytes).toBeGreaterThan(before.downloadedBytes!);
  });

  it("«Pausar todo» leaves nothing running or waiting, and «Reanudar todo» keeps the order", async () => {
    const { be, user, tick } = await renderApp({
      route: "queue",
      settings: { language: "es", concurrency: 1 },
    });
    expect(button("Pausar todo")).toBeNull();
    expect(button("Reanudar todo")).toBeNull();
    await enqueue(3);
    await tick(500);
    expect(button("Reanudar todo")).toBeNull();
    expect(screen.queryByRole("radio", { name: /En pausa/ })).toBeNull();

    await user.click(button("Pausar todo")!);
    await tick(0);
    expect(be.snapshot().jobs.map((j) => j.stage)).toEqual(["paused", "paused", "paused"]);
    expect(button("Pausar todo")).toBeNull();
    // out of the count of what is left to do
    expect(within(screen.getByTestId("nav-queue")).queryByText("3")).toBeNull();

    // its filter appears with them, and does not leave while it is in use
    await user.click(screen.getByRole("radio", { name: /En pausa/ }));
    expect(screen.getAllByTestId(/^queue-item-/)).toHaveLength(3);
    await user.click(button("Reanudar todo")!);
    await tick(0);
    expect(be.snapshot().jobs.map((j) => j.stage)).toEqual(["downloading", "queued", "queued"]);
    expect(screen.getByRole("radio", { name: /En pausa/ })).toBeChecked();
    expect(screen.queryAllByTestId(/^queue-item-/)).toHaveLength(0);
    await user.click(screen.getByRole("radio", { name: /Todas/ }));
    expect(screen.queryByRole("radio", { name: /En pausa/ })).toBeNull();
  });

  it("the button waits until yt-dlp has stopped, and an error gives it back", async () => {
    const { be, user, tick } = await renderApp({ route: "queue" });
    await enqueue(1);
    await tick(250);
    const invoke = vi.spyOn(be, "invoke");
    // accepted, but the download has not stopped yet
    invoke.mockResolvedValueOnce(null);
    await user.click(button("Pausar Video 1")!);
    expect(button("Pausar Video 1")).toBeDisabled();
    expect(button("Pausar todo")).toBeNull();
    expect(button("Cancelar Video 1")).toBeEnabled();
    act(() => {
      const [job] = Object.values(useJobs.getState().jobs);
      useJobs.getState().upsert({ ...job, stage: "paused", speed: null, eta: null });
    });
    expect(button("Reanudar Video 1")).toBeEnabled();

    act(() => {
      const [job] = Object.values(useJobs.getState().jobs);
      useJobs.getState().upsert({ ...job, stage: "downloading" });
    });
    invoke.mockRejectedValueOnce({ code: "unknown", detail: "sin respuesta" });
    await user.click(button("Pausar Video 1")!);
    await waitFor(() => expect(button("Pausar Video 1")).toBeEnabled());
    expect(within(row("Video 1")).getByText("sin respuesta")).toBeInTheDocument();
  });
});
