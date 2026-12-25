import { expect, test } from "./fixtures";

test.describe("resume after restart", () => {
  test("an unfinished download comes back in the Registro and resumes with its number", async ({
    page,
    app,
  }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    // slow enough that the download is still running when ymd "closes"
    await app.open({ scenario: "ready", speed: 1 });

    const url = page.getByTestId("home-url-input");
    await url.fill("https://www.youtube.com/watch?v=e2eResume01");
    await url.press("Enter");
    const rows = page.getByTestId(/^queue-item-/);
    await expect(rows).toHaveCount(1, { timeout: 10_000 });
    const testId = await rows.first().getAttribute("data-testid");

    await page.evaluate(() => {
      (window.__YMD_MOCK__ as { simulateRestart: () => unknown }).simulateRestart();
    });
    await expect(rows).toHaveCount(0);

    await page.getByTestId("nav-queue").click();
    const notice = page.getByTestId("queue-pending");
    await expect(notice.getByText("Hay 1 descarga sin terminar")).toBeVisible();
    await notice.getByRole("button", { name: "Reanudar" }).click();

    await expect(notice).toHaveCount(0);
    await expect(page.getByTestId(testId!)).toBeVisible();
    expect(errors).toEqual([]);
  });
});

test.describe("pause and resume", () => {
  test("a paused download holds still and finishes after resuming", async ({ page, app }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await app.open({ scenario: "ready", speed: 4 });

    const url = page.getByTestId("home-url-input");
    await url.fill("https://www.youtube.com/watch?v=e2ePause01");
    await url.press("Enter");
    await page.getByTestId("nav-queue").click();
    const row = page.getByTestId(/^queue-item-/);
    await expect(row).toHaveAttribute("data-stage", "downloading", { timeout: 10_000 });
    const bar = row.getByRole("progressbar");
    await expect(bar).not.toHaveAttribute("aria-valuenow", "0");

    await page.getByRole("button", { name: "Pausar todo" }).click();
    await expect(row).toHaveAttribute("data-stage", "paused");
    await expect(row.getByText("En pausa")).toBeVisible();
    const held = await bar.getAttribute("aria-valuenow");
    await page.waitForTimeout(500);
    expect(await bar.getAttribute("aria-valuenow")).toBe(held);

    await row.getByRole("button", { name: /^Reanudar/ }).click();
    await expect(row).toHaveAttribute("data-stage", "done", { timeout: 20_000 });
    expect(errors).toEqual([]);
  });
});
