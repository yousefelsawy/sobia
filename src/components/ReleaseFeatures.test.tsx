import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { createDemoBridge } from "../demo/demoBridge";
import type { Bridge } from "../lib/bridge";
import type { RtxHdrView, StagedUpdate, UpdateCandidate, UpdateStatus } from "../lib/types";
import { RtxHdrCard } from "./RtxHdrCard";
import { UpdateDialog } from "./UpdateDialog";

function mockBridge(overrides: Partial<Bridge>): Bridge {
  return { ...createDemoBridge(), ...overrides };
}

describe("release-polish controls", () => {
  it("explains admin rights before disabling RTX HDR, then reports the verified driver state", async () => {
    const user = userEvent.setup();
    let view: RtxHdrView = {
      available: true,
      enabled: true,
      profileName: "Grand Theft Auto VI",
      rtxHdrEnable: 1,
      driverFlags: 6,
      pendingBackup: false,
    };
    const disableRtxHdr = vi.fn(async () => {
      throw { code: "rtxElevationRequired", message: "Administrator rights are required." };
    });
    const disableRtxHdrElevated = vi.fn(async () => {
      view = { ...view, enabled: false, rtxHdrEnable: 0, driverFlags: 0, pendingBackup: true };
      return view;
    });
    const bridge = mockBridge({
      rtxHdrStatus: async () => view,
      disableRtxHdr,
      disableRtxHdrElevated,
    });
    render(<RtxHdrCard bridge={bridge} root="C:\\Games\\LMB" disabled={false} />);

    expect(await screen.findByText("RTX HDR active in driver")).toBeVisible();
    expect(screen.getByText("Grand Theft Auto VI")).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Disable RTX HDR for this game/ }));
    expect(screen.getByRole("group", { name: "Confirm RTX HDR change" })).toHaveTextContent(
      /administrator approval/i,
    );
    await user.click(screen.getByRole("button", { name: "Continue with administrator rights" }));
    await waitFor(() => expect(disableRtxHdrElevated).toHaveBeenCalledOnce());
    expect(disableRtxHdr).toHaveBeenCalledOnce();
    expect(await screen.findByText("RTX HDR not active in driver")).toBeVisible();
    expect(screen.getByText("Original values backed up")).toBeVisible();
    expect(screen.getByRole("button", { name: /Restore original RTX HDR/ })).toBeVisible();
  });

  it("never claims success when elevated RTX HDR approval fails", async () => {
    const user = userEvent.setup();
    const bridge = mockBridge({
      rtxHdrStatus: async () => ({
        available: true,
        enabled: true,
        profileName: "Grand Theft Auto VI",
        pendingBackup: true,
      }),
      disableRtxHdr: async () => {
        throw { code: "rtxElevationRequired", message: "Needs admin." };
      },
      disableRtxHdrElevated: async () => {
        throw { code: "rtxElevationFailed", message: "Administrator approval was declined." };
      },
    });
    render(<RtxHdrCard bridge={bridge} root="C:\\Games\\LMB" disabled={false} />);
    await screen.findByText("RTX HDR active in driver");
    await user.click(screen.getByRole("button", { name: /Disable RTX HDR for this game/ }));
    await user.click(screen.getByRole("button", { name: "Continue with administrator rights" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Administrator approval was declined.",
    );
    expect(screen.getByText("RTX HDR active in driver")).toBeVisible();
  });

  it("reports an unavailable signed update feed honestly and keeps LMB version visible", async () => {
    const bridge = mockBridge({
      appInfo: async () => ({ name: "Sobia", version: "0.1.0", description: "Test" }),
      checkForUpdate: async () => ({
        state: "unavailable",
        reason: {
          code: "signingKeyNotConfigured",
          message: "This build has no Sobia release signing key configured.",
        },
      }),
    });
    render(<UpdateDialog bridge={bridge} lmbVersion="0.9.1" onClose={() => undefined} />);
    expect(await screen.findByText("No update is available from here yet.")).toBeVisible();
    expect(screen.getByText(/no Sobia release signing key configured/)).toBeVisible();
    expect(screen.getByText("0.9.1")).toBeVisible();
    expect(
      screen.getByText(/never updates, migrates, or rewrites LMB or its settings/),
    ).toBeVisible();
  });

  it("downloads, verifies and asks again before running the installer", async () => {
    const user = userEvent.setup();
    const candidate: UpdateCandidate = {
      version: "0.2.0",
      tag: "v0.2.0",
      target: "windows-x86_64",
      asset: "Sobia_0.2.0_x64-setup.exe",
      sha256: "a".repeat(64),
      size: 2_097_152,
      signature: "b".repeat(128),
    };
    const status: UpdateStatus = { state: "available", currentVersion: "0.1.0", candidate };
    const staged: StagedUpdate = {
      candidate,
      path: "C:\\AppData\\updates\\setup.exe",
      bytes: 2_097_152,
    };
    const downloadUpdate = vi.fn(async () => staged);
    const installUpdate = vi.fn(async () => undefined);
    const bridge = mockBridge({
      appInfo: async () => ({ name: "Sobia", version: "0.1.0", description: "Test" }),
      checkForUpdate: async () => status,
      downloadUpdate,
      installUpdate,
    });
    render(<UpdateDialog bridge={bridge} lmbVersion="0.9.1" onClose={() => undefined} />);
    await user.click(await screen.findByRole("button", { name: "Download update" }));
    expect(await screen.findByText("Download verified.")).toBeVisible();
    expect(installUpdate).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Install Sobia update…" }));
    expect(screen.getByRole("group", { name: "Confirm update install" })).toHaveTextContent(
      /LMB files are not changed/,
    );
    await user.click(screen.getByRole("button", { name: "Run installer" }));
    await waitFor(() => expect(installUpdate).toHaveBeenCalledWith(candidate));
    expect(await screen.findByText("The Sobia installer was started.")).toBeVisible();
  });
});
