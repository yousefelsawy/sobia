import { mkdirSync } from "node:fs";
import { resolve } from "node:path";

import { expect, test } from "@playwright/test";

const shots = resolve("artifacts", "screenshots");

mount();

function mount() {
  mkdirSync(shots, { recursive: true });
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByText("Tune the picture.")).toBeVisible();
});

test("overview and primary pages render without page-level horizontal overflow", async ({
  page,
}) => {
  await page.screenshot({ path: resolve(shots, "overview-1440.png") });

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  );
  expect(overflow).toBe(false);

  const nav = page.getByRole("navigation", { name: "LMB settings" });
  await nav.getByRole("button", { name: "Display & HDR" }).click();
  await expect(page.getByRole("heading", { name: "Display & HDR", level: 1 })).toBeVisible();
  await expect(page.getByRole("heading", { name: /drag the scene with it/ })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "display-hdr-1440.png") });

  await nav.getByRole("button", { name: "Graphics" }).click();
  await expect(page.getByRole("heading", { name: "Graphics", level: 1 })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "graphics-1440.png") });

  await page.getByRole("button", { name: /changed settings$/ }).click();
  await expect(
    page.getByRole("heading", { name: /What’s different from the baseline/ }),
  ).toBeVisible();
  await page.screenshot({ path: resolve(shots, "changed-1440.png") });

  await page.getByRole("button", { name: "Appearance and colors" }).click();
  await expect(page.getByRole("heading", { name: "Make Sobia feel like yours." })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "appearance-1440.png") });

  await nav.getByRole("button", { name: "Profiles" }).click();
  await expect(page.getByRole("heading", { name: "Start from a proven setup." })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "profiles-1440.png") });
});

test("compact desktop width keeps the page usable", async ({ page }) => {
  await page.setViewportSize({ width: 1080, height: 760 });
  await page.reload();
  await expect(page.getByText("Tune the picture.")).toBeVisible();
  await page.screenshot({ path: resolve(shots, "overview-1080.png") });
  const nav = page.getByRole("navigation", { name: "LMB settings" });
  await nav.getByRole("button", { name: "Display & HDR" }).click();
  await expect(page.getByRole("complementary", { name: "HDR notes" })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "display-hdr-1080.png") });
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    ),
  ).toBe(false);
  const bounds = await page.evaluate(() => {
    const viewport = window.innerWidth;
    const right = (selector: string) =>
      document.querySelector(selector)?.getBoundingClientRect().right ?? Infinity;
    return {
      topbar: right(".topbar") <= viewport + 0.5,
      playbar: right(".playbar") <= viewport + 0.5,
      playButton: right(".play-button") <= viewport + 0.5,
      zoom: getComputedStyle(document.documentElement).zoom,
    };
  });
  expect(bounds).toEqual({ topbar: true, playbar: true, playButton: true, zoom: "1.15" });
});

test("profiles can be applied and search presents a rounded field", async ({ page }) => {
  const nav = page.getByRole("navigation", { name: "LMB settings" });
  await nav.getByRole("button", { name: "Profiles" }).click();
  const card = page.getByRole("article", { name: "Xbox Series X" });
  await card.getByRole("button", { name: "Apply Xbox Series X" }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog).toContainText("HDR targets, controls, paths and other personal settings");
  await dialog.getByRole("button", { name: "Apply Xbox Series X" }).click();
  await expect(page.getByText("Xbox Series X profile applied")).toBeVisible();
  await expect(page.getByRole("article", { name: "Xbox Series X" })).toContainText("CURRENT");
  await page.screenshot({ path: resolve(shots, "profiles-applied-1440.png") });

  await page.getByRole("button", { name: "Search settings" }).click();
  const input = page.getByRole("searchbox", { name: "Search settings" });
  await input.fill("shadow");
  await expect(page.getByRole("option").first()).toBeVisible();
  expect(await input.evaluate((element) => getComputedStyle(element).borderRadius)).toBe("0px");
  const rowRadius = await page
    .locator(".search-input-row")
    .evaluate((element) => Number.parseFloat(getComputedStyle(element).borderRadius));
  expect(rowRadius).toBeGreaterThanOrEqual(14);
  await page.screenshot({ path: resolve(shots, "search-1440.png") });
});
