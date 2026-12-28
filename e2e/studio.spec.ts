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
  await expect(page.getByRole("heading", { name: "Keep scene paper white steady." })).toBeVisible();
  await page.screenshot({ path: resolve(shots, "display-hdr-1440.png") });

  await nav.getByRole("button", { name: "Launch", exact: true }).click();
  await expect(page.getByRole("heading", { name: "DLC fix for LMB 0.9.x" })).toBeVisible();
  await expect(page.getByText("nevardasilva/lmb-truekeys-bridge", { exact: true })).toBeVisible();
  await expect(
    page.getByText(/Downloaded from the community repository, never bundled by Sobia/),
  ).toBeVisible();
  await page.screenshot({ path: resolve(shots, "launch-1440.png") });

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
  await expect(page.getByRole("heading", { name: "Keep scene paper white steady." })).toBeVisible();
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
      zoom: getComputedStyle(document.querySelector(".app-shell")!).zoom,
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
  const shell = page.locator(".app-shell");
  const geometry = () =>
    page.evaluate(() => {
      const root = document.documentElement;
      const topbar = document.querySelector(".topbar")!.getBoundingClientRect();
      const playbar = document.querySelector(".playbar")!.getBoundingClientRect();
      const actions = document.querySelector(".topbar__actions")!.getBoundingClientRect();
      const navElement = document.querySelector<HTMLElement>(".primary-nav")!;
      const nav = navElement.getBoundingClientRect();
      const shell = document.querySelector(".app-shell")!.getBoundingClientRect();
      return {
        band: root.dataset.uiBand,
        zoom: getComputedStyle(document.querySelector(".app-shell")!).zoom,
        width: root.scrollWidth,
        clientWidth: root.clientWidth,
        topbarRight: topbar.right,
        topbarTop: topbar.top,
        topbarHeight: topbar.height,
        playbarRight: playbar.right,
        actionsRight: actions.right,
        navTop: nav.top,
        navRight: nav.right,
        navScrollWidth: navElement.scrollWidth,
        navClientWidth: navElement.clientWidth,
        shellRight: shell.right,
        shellWidth: shell.width,
        appZoomVariable: getComputedStyle(root).getPropertyValue("--app-zoom"),
        shellComputedWidth: getComputedStyle(document.querySelector(".app-shell")!).width,
        innerWidth: window.innerWidth,
        viewportWidthVar: getComputedStyle(root).getPropertyValue("--app-viewport-width"),
        viewportHeightVar: getComputedStyle(root).getPropertyValue("--app-viewport-height"),
        shellInlineStyle: document.querySelector<HTMLElement>(".app-shell")!.getAttribute("style"),
      };
    });
  const noOuterPageScroll = async () => {
    const result = await page.evaluate(() => getComputedStyle(document.documentElement).overflowY);
    expect(result).toBe("hidden");
  };

  const zoomIn = page.getByRole("button", { name: "Zoom in" });
  const zoomControl = page.getByRole("group", { name: "Interface zoom" });
  await expect(zoomControl).toBeVisible();
  await expect(shell).toHaveCSS("zoom", "1.15");
  const initial = await geometry();
  expect(initial.band).toBe("compact");
  await noOuterPageScroll();
  expect(initial.width).toBeLessThanOrEqual(initial.clientWidth + 1);
  expect(
    Math.max(initial.topbarRight, initial.playbarRight, initial.actionsRight),
  ).toBeLessThanOrEqual(1440.5);

  await zoomIn.click();
  await expect(shell).toHaveCSS("zoom", "1.25");
  const larger = await geometry();
  await noOuterPageScroll();
  expect(larger.width).toBeLessThanOrEqual(larger.clientWidth + 1);
  expect(larger.topbarRight).toBeLessThanOrEqual(1440.5);
  expect(larger.navScrollWidth).toBeLessThanOrEqual(larger.navClientWidth + 1);

  await zoomIn.click();
  await expect(shell).toHaveCSS("zoom", "1.5");
  const narrowed = await geometry();
  expect(narrowed.band).toBe("narrow");
  await expect(page.locator(".insight-panel")).toBeHidden();
  await noOuterPageScroll();
  expect(narrowed.width).toBeLessThanOrEqual(narrowed.clientWidth + 1);
  expect(narrowed.navScrollWidth).toBeLessThanOrEqual(narrowed.navClientWidth + 1);
  expect(narrowed.navTop - narrowed.topbarTop).toBeLessThan(20);
  await page.screenshot({ path: resolve(shots, "overview-zoomed-150.png") });

  await zoomIn.click();
  await expect(shell).toHaveCSS("zoom", "1.75");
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
  await expect(shell).toHaveCSS("zoom", "1.15");
  expect(await page.evaluate(() => window.localStorage.getItem("sobia.zoom.v1"))).toBe("1.15");

  // The browser demo also has to remain usable in a physically narrow window.
  await page.setViewportSize({ width: 400, height: 760 });
  await expect.poll(async () => (await geometry()).band).toBe("tiny");
  await expect
    .poll(async () => {
      const current = await geometry();
      return current.width <= current.clientWidth + 1;
    })
    .toBe(true);
  const compactWindow = await geometry();
  expect(compactWindow.width).toBeLessThanOrEqual(compactWindow.clientWidth + 1);
  expect(compactWindow.topbarRight).toBeLessThanOrEqual(400.5);
  expect(compactWindow.actionsRight).toBeLessThanOrEqual(400.5);
  await expect(zoomControl).toBeVisible();
});

test.describe("motion polish", () => {
  test.use({ reducedMotion: "no-preference" });

  test("folds sections smoothly and mirrors LMB's Tree Tessellation guardrail", async ({
    page,
  }) => {
    await page.goto("/");
    await expect(page.getByText("Tune the picture.")).toBeVisible();
    const nav = page.getByRole("navigation", { name: "LMB settings" });
    await nav.getByRole("button", { name: "Graphics" }).click();
    const section = page.locator(".setting-section").filter({ hasText: "Lighting & detail" });
    const toggle = section.locator(".section-toggle");
    const reveal = section.locator(".section-body-reveal");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(await reveal.evaluate((element) => element.getBoundingClientRect().height)).toBeLessThan(
      1,
    );
    expect(
      await reveal.evaluate((element) => getComputedStyle(element).transitionProperty),
    ).toContain("grid-template-rows");

    const heightSampler = page.evaluate(async () => {
      const sections = Array.from(document.querySelectorAll(".setting-section"));
      const target = sections.find((element) =>
        element.textContent?.includes("Lighting & detail"),
      )!;
      const body = target.querySelector<HTMLElement>(".section-body-reveal")!;
      const heights: number[] = [];
      const started = performance.now();
      while (performance.now() - started < 700) {
        await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
        heights.push(body.getBoundingClientRect().height);
      }
      return heights;
    });
    await page.waitForTimeout(40);
    await toggle.click();
    const sampledHeights = await heightSampler;
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    const expanded = sampledHeights.at(-1)!;
    expect(expanded).toBeGreaterThan(100);
    expect(sampledHeights.some((height) => height > 1 && height < expanded - 1)).toBe(true);

    const treeRow = section.locator('[data-setting-id="graphics.tree_tessellation"]');
    const treeSwitch = treeRow.getByRole("switch", { name: "Tree tessellation" });
    await expect(treeSwitch).toHaveAttribute("aria-checked", "false");
    expect(
      await treeRow
        .locator(".modified-mark")
        .evaluate((element) => getComputedStyle(element).opacity),
    ).toBe("0");
    await treeSwitch.click();
    await expect(page.getByText("Tree Tessellation is enabled")).toBeVisible();
    await expect(
      page.getByText(
        "Tree Tessellation causes severe GPU overhead on foliage and is disabled by default in v0.7.0.",
      ),
    ).toBeVisible();
    await expect(treeRow.locator(".modified-mark")).toHaveClass(/is-shown/);
    await expect(treeRow.locator(".modified-mark")).toHaveCSS("opacity", "1");
    await expect(treeRow.locator(".setting-status-reveal")).toHaveClass(/is-open/);
    expect(
      await treeRow
        .locator(".setting-status-reveal")
        .evaluate((element) => getComputedStyle(element).transitionProperty),
    ).toContain("grid-template-rows");
    await page.screenshot({ path: resolve(shots, "tree-tessellation-warning-1440.png") });

    await page.getByRole("button", { name: "Disable Tree Tessellation" }).click();
    await expect(page.getByText("Tree Tessellation is enabled")).toHaveCount(0);
    await expect(treeSwitch).toHaveAttribute("aria-checked", "false");
    await expect(page.getByRole("status").filter({ hasText: "Tree tessellation" })).toBeVisible();
  });
});
