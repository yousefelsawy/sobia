import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  waitForElementToBeRemoved,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";

import App from "./App";
import { createDemoBridge, resetDemoSession } from "./demo/demoBridge";
import type { Bridge } from "./lib/bridge";
import { BUILTIN_PROFILE_DEFINITIONS } from "./lib/profiles";

const bridge = createDemoBridge();

function settingsNav() {
  return screen.getByRole("navigation", { name: "LMB settings" });
}

async function openApp() {
  render(<App bridge={bridge} />);
  await screen.findByText(/Tune the picture/);
}

/** Native-shaped profile boundary for exercising the desktop UI flow without real dialogs. */
function profileCapableBridge(): Bridge {
  const demo = createDemoBridge();
  let revision = 0;
  return {
    ...demo,
    profilesReadOnly: false,
    async applyBuiltinProfile(request) {
      const profile = BUILTIN_PROFILE_DEFINITIONS.find(
        (candidate) => candidate.id === request.profileId,
      );
      if (!profile) throw { code: "profileNotFound", message: "Unknown profile" };
      const next = structuredClone(await demo.loadSettings(""));
      next.baseline = {
        presetId: profile.id,
        presetName: profile.name,
        summary: `${profile.name} preset + LMB 0.9.1 defaults`,
      };
      next.revision = `profile-test-${++revision}`;
      return next;
    },
    async applyImportedProfile(request) {
      if (!request.contents.includes("[meta]")) {
        throw { code: "invalidProfile", message: "Not a usable profile" };
      }
      const next = structuredClone(await demo.loadSettings(""));
      next.baseline = {
        presetId: null,
        presetName: "LMB defaults",
        summary: "Imported profile + LMB 0.9.1 defaults",
      };
      next.revision = `profile-test-${++revision}`;
      return next;
    },
    async pickProfileFile() {
      return {
        name: "ps5_pro modified",
        settingCount: 7,
        strippedKeys: ["future.keep"],
        contents: '[meta]\nname = "ps5_pro modified"\n',
      };
    },
    async saveProfileExport(root) {
      return `${root}\\ps5-pro-modified.toml`;
    },
  };
}

describe("Sobia settings studio", () => {
  beforeEach(() => {
    resetDemoSession();
    window.localStorage.clear();
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 });
  });

  it("opens on a readable overview with the demo install and HDR scene summary", async () => {
    await openApp();
    expect(screen.getAllByText("LMB 0.9.1").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "15 changed settings" })).toBeVisible();
    expect(screen.getAllByText("203").length).toBeGreaterThan(0);
    expect(screen.getAllByText("0.000").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeDisabled();
    const playIcon = screen.getByRole("button", { name: "Play via LMB" }).querySelector("svg");
    expect(playIcon).toHaveAttribute("fill", "currentColor");
    expect(playIcon).toHaveAttribute("stroke-width", "0");
    for (const name of [
      "Graphics",
      "Display & HDR",
      "Controls",
      "HUD & overlay",
      "Launch",
      "Advanced",
    ]) {
      expect(within(settingsNav()).getByRole("button", { name })).toBeVisible();
    }
  });

  it("edits scene paper white without touching the floor or showing a HUD brightness control", async () => {
    const user = userEvent.setup();
    render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));

    expect(
      await screen.findByRole("heading", { name: "Keep scene paper white steady." }),
    ).toBeVisible();
    expect(screen.queryByRole("spinbutton", { name: /HUD paper white/i })).not.toBeInTheDocument();
    const scene = screen.getByRole("spinbutton", { name: "Scene paper white" });
    expect(scene).toHaveValue(203);
    await user.clear(scene);
    await user.type(scene, "215");
    await user.tab();

    await waitFor(
      () => {
        expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toHaveValue(215);
      },
      { timeout: 3000 },
    );
    expect(screen.getByRole("spinbutton", { name: "HDR peak brightness" })).toHaveValue(1532);
    expect(screen.getByRole("spinbutton", { name: "Black floor" })).toHaveValue(0);
    await waitFor(() => expect(screen.getByText("Saved · Scene paper white")).toBeVisible());

    await user.click(screen.getByRole("button", { name: "16 changed settings" }));
    expect(await screen.findByText("Scene paper white")).toBeVisible();
    expect(screen.getByText("215 nits")).toBeVisible();
  });

  it("keeps focus in a numeric control after Enter and cancels Escape edits", async () => {
    const user = userEvent.setup();
    render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));
    const scene = await screen.findByRole("spinbutton", { name: "Scene paper white" });
    await user.clear(scene);
    await user.type(scene, "216");
    await user.keyboard("{Enter}");

    await waitFor(() => expect(scene).toHaveValue(216), { timeout: 3000 });
    await waitFor(() => expect(scene).toHaveFocus());
    await waitFor(() => expect(screen.getByText("Saved · Scene paper white")).toBeVisible());

    await user.clear(scene);
    await user.type(scene, "999");
    await user.keyboard("{Escape}");
    expect(scene).toHaveValue(216);
    expect(scene).not.toHaveAttribute("aria-invalid");
  });

  it("shows all changes under one baseline and reverts a setting through confirmation", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.click(screen.getByRole("button", { name: "15 changed settings" }));

    expect(
      screen.getByRole("heading", { name: /What’s different from the baseline/ }),
    ).toBeVisible();
    expect(screen.getAllByText("PS5 Pro preset + LMB 0.9.1 defaults").length).toBeGreaterThan(0);
    expect(screen.getByText("Upscaling quality")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Revert Upscaling quality to baseline" }));
    expect(screen.getByRole("alertdialog")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Revert setting" }));

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "14 changed settings" })).toBeVisible(),
    );
    expect(
      within(screen.getByRole("main")).queryByText("Upscaling quality"),
    ).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
  });

  it("searches across pages and focuses a matching setting", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.keyboard("{Control>}k{/Control}");
    const dialog = await screen.findByRole("dialog", { name: "Search settings" });
    const input = within(dialog).getByRole("searchbox", { name: "Search settings" });
    await user.type(input, "hud");
    expect(within(dialog).getByRole("searchbox")).toBe(input);
    await user.clear(input);
    await user.type(input, "scene paper white");
    const result = await within(dialog).findByRole("option", { name: /Scene paper white/ });
    await user.click(result);

    expect(screen.queryByRole("dialog", { name: "Search settings" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Display & HDR", level: 1 })).toBeVisible();
    expect(
      screen.getByRole("complementary", { name: "Selected setting details" }),
    ).toHaveTextContent("Scene paper white");
    await waitFor(() =>
      expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toHaveFocus(),
    );
    expect(
      screen
        .getByRole("spinbutton", { name: "Scene paper white" })
        .closest('[data-setting-id="hdr.scene-paper-white"]'),
    ).toHaveClass("is-spotlight");

    // Editing another setting refreshes the snapshot; the earlier search
    // request must not replay and steal focus from the active control.
    const floor = screen.getByRole("spinbutton", { name: "Black floor" });
    await user.clear(floor);
    await user.type(floor, "0.1");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(floor).toHaveValue(0.1), { timeout: 3000 });
    await new Promise((resolve) => window.setTimeout(resolve, 180));
    expect(floor).toHaveFocus();
    expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).not.toHaveFocus();
  });

  it("traps search focus, closes from anywhere with Escape, and restores the opener", async () => {
    const user = userEvent.setup();
    await openApp();
    const opener = screen.getByRole("button", { name: "Search settings" });
    await user.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Search settings" });
    const input = within(dialog).getByRole("searchbox", { name: "Search settings" });
    expect(input).toHaveFocus();

    await user.tab({ shift: true });
    expect(dialog.contains(document.activeElement)).toBe(true);
    for (let index = 0; index < 15; index += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Search settings" })).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("confines confirmation focus, blocks search underneath, and restores the revert button", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.click(screen.getByRole("button", { name: "15 changed settings" }));
    const revert = screen.getByRole("button", { name: "Revert Upscaling quality to baseline" });
    await user.click(revert);
    const dialog = await screen.findByRole("alertdialog");
    const cancel = within(dialog).getByRole("button", { name: "Cancel" });
    const confirm = within(dialog).getByRole("button", { name: "Revert setting" });
    expect(cancel).toHaveFocus();

    await user.tab();
    expect(confirm).toHaveFocus();
    await user.tab();
    expect(cancel).toHaveFocus();
    await user.keyboard("{Control>}k{/Control}");
    expect(screen.queryByRole("dialog", { name: "Search settings" })).not.toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBeVisible();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(revert).toHaveFocus();
  });

  it("persists a chosen built-in appearance theme", async () => {
    const user = userEvent.setup();
    const { container } = render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(screen.getByRole("button", { name: "Appearance and colors" }));
    expect(screen.getByRole("heading", { name: "Make Sobia feel like yours." })).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Midnight Iris/ }));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("midnight-iris"));
    expect(container.querySelector(".app-shell")).toBeTruthy();
    expect(window.localStorage.getItem("sobia.theme.v1")).toContain("midnight-iris");
  });

  it("offers the black-and-white Graphite Monochrome dark theme", async () => {
    const user = userEvent.setup();
    const { container } = render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(screen.getByRole("button", { name: "Appearance and colors" }));
    await user.click(screen.getByRole("button", { name: /Graphite Monochrome/ }));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("graphite-monochrome"));
    expect(container.querySelector(".app-shell")).toBeTruthy();
    expect(window.localStorage.getItem("sobia.theme.v1")).toContain("graphite-monochrome");
    expect(
      getComputedStyle(document.documentElement).getPropertyValue("--color-accent").trim(),
    ).toBe("#e6e6e6");
  });

  it("seeds the custom palette from a newly chosen base theme", async () => {
    const user = userEvent.setup();
    render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(screen.getByRole("button", { name: "Appearance and colors" }));
    const base = screen.getByRole("combobox", { name: /Start from/ });
    const canvas = screen.getByLabelText("Canvas color") as HTMLInputElement;
    const before = canvas.value;
    await user.selectOptions(base, "paper-lilac");
    expect(base).toHaveValue("paper-lilac");
    expect(canvas.value).not.toBe(before);
  });

  it("applies a built-in LMB profile after confirmation", async () => {
    const user = userEvent.setup();
    render(<App bridge={profileCapableBridge()} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Profiles" }));
    expect(screen.getByRole("heading", { name: "Start from a proven setup." })).toBeVisible();
    expect(screen.getByText("ACTIVE LMB PROFILE")).toBeVisible();
    const card = screen.getByRole("article", { name: "Xbox Series X" });
    await user.click(within(card).getByRole("button", { name: "Apply Xbox Series X" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("LMB PROFILE");
    await user.click(within(dialog).getByRole("button", { name: "Apply Xbox Series X" }));

    expect(await screen.findByText("Xbox Series X profile applied")).toBeVisible();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Import profile" })).toHaveFocus(),
    );
    const activeCard = screen.getByRole("article", { name: "Xbox Series X" });
    expect(within(activeCard).getByRole("button", { name: "Current profile" })).toBeDisabled();
    expect(within(activeCard).getByText("CURRENT")).toBeVisible();
  });

  it("exports and imports a portable profile through the native bridge contract", async () => {
    const user = userEvent.setup();
    render(<App bridge={profileCapableBridge()} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Profiles" }));
    await user.click(screen.getByRole("button", { name: "Export profile" }));
    expect(await screen.findByText(/Profile exported to .*ps5-pro-modified\.toml$/)).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Import profile" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("IMPORT PROFILE");
    expect(dialog).toHaveTextContent("Import “ps5_pro modified”?");
    expect(dialog).toHaveTextContent("1 machine-specific or unsupported value is left out");
    await user.click(within(dialog).getByRole("button", { name: "Import and apply" }));
    expect(await screen.findByText("Imported profile “ps5_pro modified” applied")).toBeVisible();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Import profile" })).toHaveFocus(),
    );
    expect(screen.getByText("Custom / modified")).toBeVisible();
  });

  it("honestly disables profile mutations in the synthetic browser preview", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.click(within(settingsNav()).getByRole("button", { name: "Profiles" }));
    expect(screen.getByRole("button", { name: "Apply Xbox Series X" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Export profile" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Import profile" })).toBeDisabled();
    expect(screen.getByText(/Profile changes are disabled in this browser preview/)).toBeVisible();
  });

  it("starts zoomed to 115 percent and supports Ctrl+wheel, keyboard, and reset controls", async () => {
    const user = userEvent.setup();
    await openApp();
    const zoomValue = () => document.documentElement.style.getPropertyValue("--app-zoom");
    expect(zoomValue()).toBe("1.15");
    expect(screen.getByRole("button", { name: "Zoom 115 percent. Reset zoom" })).toBeVisible();

    fireEvent.wheel(window, { deltaY: -120, ctrlKey: true });
    await waitFor(() => expect(zoomValue()).toBe("1.25"));
    expect(screen.getByRole("button", { name: "Zoom 125 percent. Reset zoom" })).toBeVisible();

    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    await waitFor(() => expect(zoomValue()).toBe("1.15"));
    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    await waitFor(() => expect(zoomValue()).toBe("1.1"));
    await user.click(screen.getByRole("button", { name: "Zoom 110 percent. Reset zoom" }));
    await waitFor(() => expect(zoomValue()).toBe("1.15"));
    expect(window.localStorage.getItem("sobia.zoom.v1")).toBe("1.15");
  });

  it("starts with essentials open and remembers an explicit Show all choice", async () => {
    const user = userEvent.setup();
    const first = render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Graphics" }));
    expect(screen.getByRole("button", { name: "Essentials" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    const toggles = () =>
      Array.from(first.container.querySelectorAll<HTMLButtonElement>(".section-toggle"));
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "true");
    expect(toggles().some((toggle) => toggle.getAttribute("aria-expanded") === "false")).toBe(true);

    await user.click(screen.getByRole("button", { name: "Show all" }));
    expect(toggles().every((toggle) => toggle.getAttribute("aria-expanded") === "true")).toBe(true);
    expect(window.localStorage.getItem("sobia.detail-level.v1")).toBe("all");
    first.unmount();

    const second = render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Graphics" }));
    expect(screen.getByRole("button", { name: "Show all" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(
      Array.from(second.container.querySelectorAll(".section-toggle")).every(
        (toggle) => toggle.getAttribute("aria-expanded") === "true",
      ),
    ).toBe(true);
  });

  it("warns about Tree Tessellation like LMB and disables it in one click", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.keyboard("{Control>}k{/Control}");
    const search = await screen.findByRole("searchbox", { name: "Search settings" });
    await user.type(search, "tree tessellation");
    await user.click(await screen.findByRole("option", { name: /Tree tessellation/ }));

    const toggle = await screen.findByRole("switch", { name: "Tree tessellation" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByText("Tree Tessellation is enabled")).not.toBeInTheDocument();
    await user.click(toggle);

    expect(await screen.findByText("Tree Tessellation is enabled")).toBeVisible();
    expect(
      screen.getByText(
        /causes severe GPU overhead on foliage and is disabled by default in v0\.7\.0/,
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Disable Tree Tessellation" }));
    await waitFor(() =>
      expect(screen.queryByText("Tree Tessellation is enabled")).not.toBeInTheDocument(),
    );
    expect(await screen.findByRole("switch", { name: "Tree tessellation" })).toHaveAttribute(
      "aria-checked",
      "false",
    );
  });

  it("auto-dismisses saved feedback even when it offers Undo", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));
    const scene = await screen.findByRole("spinbutton", { name: "Scene paper white" });
    await user.clear(scene);
    await user.type(scene, "215");
    await user.tab();
    expect(await screen.findByText(/Saved · Scene paper white/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Undo" })).toBeVisible();
    await waitForElementToBeRemoved(() => screen.queryByText(/Saved · Scene paper white/), {
      timeout: 8500,
    });
    expect(screen.queryByRole("button", { name: "Undo" })).not.toBeInTheDocument();
  }, 14000);

  it("keeps controls visually steady while a save is in flight", async () => {
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const slowBridge: Bridge = {
      ...bridge,
      async applySettings(request) {
        await gate;
        return bridge.applySettings(request);
      },
    };
    const user = userEvent.setup();
    render(<App bridge={slowBridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));
    const scene = await screen.findByRole("spinbutton", { name: "Scene paper white" });
    await user.clear(scene);
    await user.type(scene, "215");
    await user.tab();

    await waitFor(() => expect(document.querySelector(".app-shell")).toHaveClass("is-writing"));
    expect(scene).toBeDisabled();
    expect(screen.getByRole("button", { name: /Play via LMB/ })).toBeDisabled();
    await act(async () => {
      release();
    });
    await waitFor(() => expect(document.querySelector(".app-shell")).not.toHaveClass("is-writing"));
    await waitFor(() => expect(scene).toBeEnabled());
    expect(scene).toHaveValue(215);
  });
});
