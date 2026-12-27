import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";

import App from "./App";
import { createDemoBridge, resetDemoSession } from "./demo/demoBridge";

const bridge = createDemoBridge();

function settingsNav() {
  return screen.getByRole("navigation", { name: "LMB settings" });
}

async function openApp() {
  render(<App bridge={bridge} />);
  await screen.findByText(/Tune the picture/);
}

describe("Sobia settings studio", () => {
  beforeEach(() => {
    resetDemoSession();
    window.localStorage.clear();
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
});
