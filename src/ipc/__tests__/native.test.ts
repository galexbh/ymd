import { beforeEach, describe, expect, it, vi } from "vitest";

const plugin = vi.hoisted(() => ({
  isPermissionGranted: vi.fn<() => Promise<boolean>>(),
  requestPermission: vi.fn<() => Promise<string>>(),
  sendNotification: vi.fn(),
}));
vi.mock("@tauri-apps/plugin-notification", () => plugin);

import { inTauri, notifySystem } from "../native";
import { installMockBackend } from "../mock";
import { appWindow } from "../window";

describe("a notification of the system", () => {
  beforeEach(() => {
    plugin.isPermissionGranted.mockReset();
    plugin.requestPermission.mockReset();
    plugin.sendNotification.mockReset();
  });

  it("goes out without asking when it was allowed before", async () => {
    plugin.isPermissionGranted.mockResolvedValue(true);
    await notifySystem("Texto guardado", "Un título");
    expect(plugin.requestPermission).not.toHaveBeenCalled();
    expect(plugin.sendNotification).toHaveBeenCalledWith({
      title: "Texto guardado",
      body: "Un título",
    });
  });

  it.each([
    ["granted", 1],
    ["denied", 0],
  ])("asks first, and with «%s» goes out %i times", async (answer, times) => {
    plugin.isPermissionGranted.mockResolvedValue(false);
    plugin.requestPermission.mockResolvedValue(answer);
    await notifySystem("ymd", "");
    expect(plugin.sendNotification).toHaveBeenCalledTimes(times);
  });
});

describe("the window", () => {
  it("does what it is asked", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    expect(inTauri()).toBe(true);
    const invoke = vi.spyOn(be, "invoke").mockResolvedValue(undefined);
    await appWindow.minimize();
    await appWindow.toggleMaximize();
    await appWindow.setTheme("dark");
    await appWindow.setTheme(null);
    await appWindow.close();
    expect(await appWindow.isMaximized()).toBe(false);
    expect(invoke.mock.calls.map(([cmd]) => cmd.replace("plugin:window|", ""))).toEqual([
      "minimize",
      "toggle_maximize",
      "set_theme",
      "set_theme",
      "close",
      "is_maximized",
    ]);
  });
});
