import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { createDemoBridge } from "../demo/demoBridge";
import type { Bridge } from "../lib/bridge";
import type { RtxHdrView, StagedUpdate, UpdateCandidate, UpdateStatus } from "../lib/types";
import { RtxHdrCard } from "./RtxHdrCard";
import { UpdateDialog } from "./UpdateDialog";
import { DlcFixCard } from "./DlcFixCard";
import { LaunchBehaviorCard } from "./LaunchBehaviorCard";
import type { DlcFixStatus } from "../lib/types";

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

describe("community DLC fix option", () => {
  const baseStatus: DlcFixStatus = {
    sourceRepository: "nevardasilva/lmb-truekeys-bridge",
    releaseTag: "v1.0.0",
    releaseUrl: "https://github.com/nevardasilva/lmb-truekeys-bridge/releases/tag/v1.0.0",
    assetName: "larp_runtime.zip",
    assetSha256: "96888a447233a9974b9b2c278960a0744958547ccf8b9debf934beab5a83d903",
    license: "GPL-3.0-or-later",
    managedDllPath: "C:/Users/Test/AppData/Local/Sobia/dlc-fix/v1.0.0/larp_runtime.dll",
    dllReady: false,
    overridePath: null,
    active: false,
    foreignOverride: false,
  };

  it("names the upstream repo, license and unsigned DLL before downloading only the DLC fix", async () => {
    const user = userEvent.setup();
    let current = { ...baseStatus };
    const dlcFixDownloadAndEnable = vi.fn(async () => {
      current = {
        ...current,
        dllReady: true,
        active: true,
        overridePath: current.managedDllPath,
      };
      return { snapshot: {} as never, status: current };
    });
    const onApplied = vi.fn();
    const bridge = mockBridge({ dlcFixStatus: async () => current, dlcFixDownloadAndEnable });
    render(
      <DlcFixCard
        bridge={bridge}
        root={"C:\\Games\\LMB"}
        expectedRevision="rev-1"
        disabled={false}
        onApplied={onApplied}
      />,
    );
    expect(await screen.findByText("Not installed")).toBeVisible();
    expect(
      screen.getByText(/Downloaded from the community repository, never bundled/),
    ).toBeVisible();
    expect(screen.getByText("nevardasilva/lmb-truekeys-bridge")).toBeVisible();
    expect(screen.getByText(/unsigned third-party/)).toBeVisible();
    expect(screen.getByText(/TrueKeys bridge is not installed or changed/)).toBeVisible();

    await user.click(screen.getByRole("button", { name: /Download DLC fix/ }));
    expect(screen.getByRole("group", { name: "Confirm DLC fix download" })).toHaveTextContent(
      /github.com\/nevardasilva\/lmb-truekeys-bridge/,
    );
    expect(screen.getByRole("group", { name: "Confirm DLC fix download" })).toHaveTextContent(
      /unsigned GPL-3\.0-or-later/,
    );
    expect(dlcFixDownloadAndEnable).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Download and enable" }));
    await waitFor(() =>
      expect(dlcFixDownloadAndEnable).toHaveBeenCalledWith("C:\\Games\\LMB", "rev-1"),
    );
    expect(await screen.findByText("Active")).toBeVisible();
    expect(onApplied).toHaveBeenCalledWith(expect.anything(), "DLC fix downloaded and enabled");
    expect(screen.getByRole("button", { name: /Disable DLC fix/ })).toBeVisible();
  });

  it("never overwrites another tool's LARP_RUNTIME_DLL override", async () => {
    const bridge = mockBridge({
      dlcFixStatus: async () => ({
        ...baseStatus,
        overridePath: "C:/Other-Loader/runtime.dll",
        foreignOverride: true,
      }),
    });
    render(
      <DlcFixCard
        bridge={bridge}
        root={"C:\\Games\\LMB"}
        expectedRevision="rev-1"
        disabled={false}
        onApplied={() => undefined}
      />,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sobia will not overwrite or remove another tool's runtime override.",
    );
    expect(screen.queryByRole("button", { name: /DLC fix/ })).not.toBeInTheDocument();
  });
});

describe("memory saver preference", () => {
  it("explains auto-close and exposes an accessible on/off switch", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const { rerender } = render(
      <LaunchBehaviorCard autoClose disabled={false} onChange={onChange} />,
    );
    const toggle = screen.getByRole("switch", { name: "Close Sobia while you play" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(/Sobia closes its window to free WebView memory/)).toBeVisible();
    await user.click(toggle);
    expect(onChange).toHaveBeenCalledWith(false);
    rerender(<LaunchBehaviorCard autoClose={false} disabled={false} onChange={onChange} />);
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.getByText(/keeping live launch status, the log excerpt/)).toBeVisible();
  });
});
