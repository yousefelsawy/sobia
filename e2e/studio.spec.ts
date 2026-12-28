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
  await expect(page.locator(".insight-panel")).toBeHidden();
  await expect(page.getByRole("heading", { name: /drag the scene with it/ })).toBeVisible();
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

test("browser preview keeps profile changes disabled and search presents a rounded field", async ({
  page,
}) => {
  const nav = page.getByRole("navigation", { name: "LMB settings" });
  await nav.getByRole("button", { name: "Profiles" }).click();
  const card = page.getByRole("article", { name: "Xbox Series X" });
  await expect(card.getByRole("button", { name: "Apply Xbox Series X" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Export profile" })).toBeDisabled();
  await expect(
    page.getByText(/Profile changes are disabled in this browser preview/),
  ).toBeVisible();
  await page.screenshot({ path: resolve(shots, "profiles-1440.png") });
  await expect(page.getByRole("article", { name: "Xbox Series X" })).not.toContainText("CURRENT");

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

test("visible zoom controls reflow the browser preview without clipping at supported levels", async ({
  page,
}) => {
  const html = page.locator("html");
  const geometry = () =>
    page.evaluate(() => {
      const root = document.documentElement;
      const topbar = document.querySelector(".topbar")!.getBoundingClientRect();
      const playbar = document.querySelector(".playbar")!.getBoundingClientRect();
      const actions = document.querySelector(".topbar__actions")!.getBoundingClientRect();
      const nav = document.querySelector(".primary-nav")!.getBoundingClientRect();
      return {
        band: root.dataset.uiBand,
        zoom: getComputedStyle(root).zoom,
        width: root.scrollWidth,
        clientWidth: root.clientWidth,
        height: root.scrollHeight,
        clientHeight: root.clientHeight,
        topbarRight: topbar.right,
        topbarHeight: topbar.height,
        playbarRight: playbar.right,
        actionsRight: actions.right,
        navTop: nav.top,
        navRight: nav.right,
      };
    });

  const zoomIn = page.getByRole("button", { name: "Zoom in" });
  const zoomControl = page.getByRole("group", { name: "Interface zoom" });
  await expect(zoomControl).toBeVisible();
  await expect(html).toHaveCSS("zoom", "1.15");
  const initial = await geometry();
  expect(initial.band).toBe("compact");
  expect(initial.height).toBeLessThanOrEqual(initial.clientHeight + 1);
  expect(initial.width).toBeLessThanOrEqual(initial.clientWidth + 1);
  expect(
    Math.max(initial.topbarRight, initial.playbarRight, initial.actionsRight),
  ).toBeLessThanOrEqual(1440.5);

  await zoomIn.click();
  await expect(html).toHaveCSS("zoom", "1.25");
  const larger = await geometry();
  expect(larger.height).toBeLessThanOrEqual(larger.clientHeight + 1);
  expect(larger.width).toBeLessThanOrEqual(larger.clientWidth + 1);
  expect(larger.topbarRight).toBeLessThanOrEqual(1440.5);

  await zoomIn.click();
  await expect(html).toHaveCSS("zoom", "1.5");
  const narrowed = await geometry();
  expect(narrowed.band).toBe("narrow");
  await expect(page.locator(".insight-panel")).toBeHidden();
  expect(narrowed.height).toBeLessThanOrEqual(narrowed.clientHeight + 1);
  expect(narrowed.width).toBeLessThanOrEqual(narrowed.clientWidth + 1);

  await zoomIn.click();
  await expect(html).toHaveCSS("zoom", "1.75");
  const wrapped = await geometry();
  expect(wrapped.band).toBe("mobile");
  await expect(zoomControl).toBeVisible();
  expect(wrapped.width).toBeLessThanOrEqual(wrapped.clientWidth + 1);
  expect(
    Math.max(wrapped.topbarRight, wrapped.playbarRight, wrapped.actionsRight),
  ).toBeLessThanOrEqual(1440.5);
  expect(wrapped.navTop).toBeGreaterThan(70);
  await page.screenshot({ path: resolve(shots, "overview-zoomed-175.png") });

  await page.getByRole("button", { name: "Zoom 175 percent. Reset zoom" }).click();
  await expect(html).toHaveCSS("zoom", "1.15");
  expect(await page.evaluate(() => window.localStorage.getItem("sobia.zoom.v1"))).toBe("1.15");
});
