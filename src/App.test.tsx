import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

  it("opens on a readable overview with the demo install and HDR split", async () => {
    await openApp();
    expect(screen.getAllByText("LMB 0.9.1").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "16 changed settings" })).toBeVisible();
    expect(screen.getAllByText("120").length).toBeGreaterThan(0);
    expect(screen.getAllByText("203").length).toBeGreaterThan(0);
    expect(screen.getAllByText("0.000").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeDisabled();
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

  it("edits HUD luminance without changing the scene or black floor", async () => {
    const user = userEvent.setup();
    render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));

    expect(await screen.findByText(/shouldn’t drag the scene with it/)).toBeVisible();
    const hud = screen.getByRole("spinbutton", { name: "HUD paper white" });
    expect(hud).toHaveValue(120);
    await user.clear(hud);
    await user.type(hud, "135");
    await user.tab();

    await waitFor(
      () => {
        expect(screen.getByRole("spinbutton", { name: "HUD paper white" })).toHaveValue(135);
      },
      { timeout: 3000 },
    );
    expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toHaveValue(203);
    expect(screen.getByRole("spinbutton", { name: "Black floor" })).toHaveValue(0);
    await waitFor(() => expect(screen.getByText("Saved · HUD paper white")).toBeVisible());

    await user.click(screen.getByRole("button", { name: "16 changed settings" }));
    expect(await screen.findByText("HUD paper white")).toBeVisible();
    expect(screen.getByText("135 nits")).toBeVisible();
    expect(screen.getByText("150 nits")).toBeVisible();
  });

  it("keeps focus in a numeric control after Enter and cancels Escape edits", async () => {
    const user = userEvent.setup();
    render(<App bridge={bridge} />);
    await screen.findByText(/Tune the picture/);
    await user.click(within(settingsNav()).getByRole("button", { name: "Display & HDR" }));
    const hud = await screen.findByRole("spinbutton", { name: "HUD paper white" });
    await user.clear(hud);
    await user.type(hud, "136");
    await user.keyboard("{Enter}");

    await waitFor(() => expect(hud).toHaveValue(136), { timeout: 3000 });
    await waitFor(() => expect(hud).toHaveFocus());
    await waitFor(() => expect(screen.getByText("Saved · HUD paper white")).toBeVisible());

    await user.clear(hud);
    await user.type(hud, "999");
    await user.keyboard("{Escape}");
    expect(hud).toHaveValue(136);
    expect(hud).not.toHaveAttribute("aria-invalid");
  });

  it("shows all changes under one baseline and reverts a setting through confirmation", async () => {
    const user = userEvent.setup();
    await openApp();
    await user.click(screen.getByRole("button", { name: "16 changed settings" }));

    expect(
      screen.getByRole("heading", { name: /What’s different from the baseline/ }),
    ).toBeVisible();
    expect(screen.getAllByText("PS5 Pro preset + LMB 0.9.1 defaults").length).toBeGreaterThan(0);
    expect(screen.getByText("HUD paper white")).toBeVisible();
    expect(screen.getByText("120 nits")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Revert Upscaling quality to baseline" }));
    expect(screen.getByRole("alertdialog")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Revert setting" }));

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "15 changed settings" })).toBeVisible(),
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
    await user.type(input, "hud paper white");
    const result = await within(dialog).findByRole("option", { name: /HUD paper white/ });
    await user.click(result);

    expect(screen.queryByRole("dialog", { name: "Search settings" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Display & HDR", level: 1 })).toBeVisible();
    expect(
      screen.getByRole("complementary", { name: "Selected setting details" }),
    ).toHaveTextContent("HUD paper white");
    await waitFor(() =>
      expect(screen.getByRole("spinbutton", { name: "HUD paper white" })).toHaveFocus(),
    );
    expect(
      screen
        .getByRole("spinbutton", { name: "HUD paper white" })
        .closest('[data-setting-id="hdr.hud-paper-white"]'),
    ).toHaveClass("is-spotlight");

    // Editing another setting refreshes the snapshot; the earlier search
    // request must not replay and steal focus from the active control.
    const scene = screen.getByRole("spinbutton", { name: "Scene paper white" });
    await user.clear(scene);
    await user.type(scene, "204");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(scene).toHaveValue(204), { timeout: 3000 });
    await new Promise((resolve) => window.setTimeout(resolve, 180));
    expect(scene).toHaveFocus();
    expect(screen.getByRole("spinbutton", { name: "HUD paper white" })).not.toHaveFocus();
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
    await user.click(screen.getByRole("button", { name: "16 changed settings" }));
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
    expect(document.documentElement.style.zoom).toBe("1.15");
    expect(screen.getByRole("button", { name: "Zoom 115 percent. Reset zoom" })).toBeVisible();

    fireEvent.wheel(window, { deltaY: -120, ctrlKey: true });
    await waitFor(() => expect(document.documentElement.style.zoom).toBe("1.25"));
    expect(screen.getByRole("button", { name: "Zoom 125 percent. Reset zoom" })).toBeVisible();

    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    await waitFor(() => expect(document.documentElement.style.zoom).toBe("1.15"));
    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    await waitFor(() => expect(document.documentElement.style.zoom).toBe("1.1"));
    await user.click(screen.getByRole("button", { name: "Zoom 110 percent. Reset zoom" }));
    await waitFor(() => expect(document.documentElement.style.zoom).toBe("1.15"));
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
});
