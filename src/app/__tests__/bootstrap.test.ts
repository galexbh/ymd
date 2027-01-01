import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setupI18n } from "../../i18n";
import { events } from "../../ipc/events";
import { installMockBackend } from "../../ipc/mock";
import type { Job } from "../../ipc/types";
import { useAlbums } from "../../store/albums";
import { useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useToasts } from "../../ui";
import { announce, useBootstrap } from "../useBootstrap";
import { resetStores } from "./harness";

const job = (stage: Job["stage"]): Job => ({
  id: "j",
  seq: 1,
  url: "https://example.com/j",
  title: "Clip",
  thumbnail: null,
  presetId: "best",
  kind: "video",
  stage,
  progress: stage === "done" ? 1 : 0.5,
  downloadedBytes: null,
  totalBytes: null,
  speed: null,
  eta: null,
  outputDir: "",
  filepath: null,
  error: null,
  playlistIndex: null,
  playlistCount: null,
  createdAt: "",
  finishedAt: null,
  clip: null,
  notFiled: false,
  noAlbum: false,
});

beforeEach(() => {
  setupI18n("es");
  resetStores();
});
afterEach(() => vi.restoreAllMocks());

describe("announce (a download was filed)", () => {
  it("re-queries the catalog only while it is on screen", () => {
    const refresh = vi.fn(async () => {});
    const load = vi.fn(async () => {});
    useHistory.setState({ status: "ready", refresh });
    useAlbums.setState({ load });

    useNav.getState().navigate("receive");
    announce(job("done"), job("downloading"));
    expect(refresh).not.toHaveBeenCalled();
    expect(load).not.toHaveBeenCalled();
    expect(useToasts.getState().toasts).toHaveLength(1);

    useNav.getState().navigate("catalog");
    announce({ ...job("done"), id: "k" }, { ...job("downloading"), id: "k" });
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(load).toHaveBeenCalledTimes(1);
  });

  // A list that stops may have filed some, and what is on its way has not.
  it.each([
    ["error", 1],
    ["paused", 1],
    ["canceled", 1],
    ["merging", 0],
    ["downloading", 0],
  ] as const)("asks for the catalog and the albums again: %s", (stage, times) => {
    const refresh = vi.fn(async () => {});
    const load = vi.fn(async () => {});
    useHistory.setState({ status: "ready", refresh });
    useAlbums.setState({ load });
    useNav.getState().navigate("catalog");
    announce(job(stage), job("downloading"));
    expect(refresh).toHaveBeenCalledTimes(times);
    expect(load).toHaveBeenCalledTimes(times);
    expect(useToasts.getState().toasts).toEqual([]);
  });
});

describe("announce (a download that is not in the catalog)", () => {
  it.each([
    [null, "El archivo se descargó, pero no está en el Catálogo"],
    [3, "Al menos un archivo de la lista se descargó, pero no está en el Catálogo"],
  ])("does not say that it was filed (%s)", (playlistCount, title) => {
    const over = { filepath: "C:\\a.mp4", notFiled: true, playlistCount };
    announce({ ...job("done"), ...over }, { ...job("downloading"), ...over });
    const [toast, ...rest] = useToasts.getState().toasts;
    expect(rest).toEqual([]);
    expect(toast).toMatchObject({ tone: "warning", title, body: "Clip" });
    // the file is there
    expect(toast.actions).toHaveLength(1);
  });

  it("says once that there was no room for its album", () => {
    const over = { filepath: "C:\\a.mp4", noAlbum: true, playlistCount: 3 };
    for (const [stage, before] of [
      ["downloading", "queued"],
      ["merging", "downloading"],
      ["done", "merging"],
    ] as const) {
      announce({ ...job(stage), ...over }, { ...job(before), ...over });
    }
    const title = "No caben más álbumes: la descarga está en el Catálogo, sin álbum";
    expect(useToasts.getState().toasts).toMatchObject([{ tone: "warning", title, body: "Clip" }]);
  });
});

describe("useBootstrap", () => {
  it("a failed event subscription is reported, not left as an unhandled rejection", async () => {
    installMockBackend({ clock: "manual" });
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    const offProgress = vi.fn();
    vi.spyOn(events, "onDepsProgress").mockResolvedValue(offProgress);
    vi.spyOn(events, "onDepsChanged").mockRejectedValue(new Error("listen failed"));
    const { unmount } = renderHook(() => useBootstrap());
    await waitFor(() => expect(error).toHaveBeenCalled());
    expect(String(error.mock.calls[0][1])).toMatch(/listen failed/);
    // what did connect is still undone on unmount; what failed already cleaned up after itself
    expect(offProgress).toHaveBeenCalledTimes(1);
    unmount();
  });
});
