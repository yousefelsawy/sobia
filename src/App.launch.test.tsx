import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import App from "./App";
import { createDemoBridge, resetDemoSession } from "./demo/demoBridge";
import type { Bridge } from "./lib/bridge";
import type { LaunchStatus, SettingsSnapshot } from "./lib/types";

const ROOT = "C:\\Games\\LarpMoreBetter";

function createHarness() {
  const demo = createDemoBridge();
  let launchState: LaunchStatus = {
    phase: "idle",
    exitCode: null,
    error: null,
    root: null,
  };
  const startLaunch = vi.fn(async (requestedRoot: string) => {
    launchState = { phase: "running", exitCode: null, error: null, root: requestedRoot };
    return launchState;
  });
  const launchStatus = vi.fn(async () => launchState);
  const closeWhilePlaying = vi.fn(async () => undefined);
  const readLaunchLog = vi.fn(async () => ({
    file: "logs/play.log.err",
    content: "ERROR: the synthetic fixture rejected this launch",
  }));
  const loadSettings = vi.fn(async (): Promise<SettingsSnapshot> => {
    const snapshot = await demo.loadSettings("");
    return {
      ...snapshot,
      locked: launchState.phase === "running",
      install: { ...snapshot.install, root: ROOT },
    };
  });
  const bridge: Bridge = {
    mode: "native",
    appInfo: () => demo.appInfo(),
    loadSettings,
    chooseInstallFolder: () => demo.chooseInstallFolder(),
    applySettings: (request) => demo.applySettings(request),
    resetHdrOverrides: (request) => demo.resetHdrOverrides(request),
    applyBuiltinProfile: (request) => demo.applyBuiltinProfile(request),
    applyImportedProfile: (request) => demo.applyImportedProfile(request),
    pickProfileFile: () => demo.pickProfileFile(),
    saveProfileExport: (root) => demo.saveProfileExport(root),
    startLaunch,
    closeWhilePlaying,
    launchStatus,
    readLaunchLog,
    rtxHdrStatus: (root) => demo.rtxHdrStatus(root),
    disableRtxHdr: (root) => demo.disableRtxHdr(root),
    disableRtxHdrElevated: (root) => demo.disableRtxHdrElevated(root),
    restoreRtxHdr: (root) => demo.restoreRtxHdr(root),
    restoreRtxHdrElevated: (root) => demo.restoreRtxHdrElevated(root),
    checkForUpdate: () => demo.checkForUpdate(),
    downloadUpdate: (candidate) => demo.downloadUpdate(candidate),
    installUpdate: (candidate) => demo.installUpdate(candidate),
    dlcFixStatus: (root) => demo.dlcFixStatus(root),
    dlcFixDownloadAndEnable: (root, expectedRevision) =>
      demo.dlcFixDownloadAndEnable(root, expectedRevision),
    dlcFixDisable: (root, expectedRevision) => demo.dlcFixDisable(root, expectedRevision),
    detectHdrDisplay: async () => ({
      peakNits: 1532,
      maxFullFrameNits: 1532,
      displayName: "\\\\?\\DISPLAY#SYNTHETIC",
      hdrActive: true,
    }),
  };
  return {
    bridge,
    startLaunch,
    closeWhilePlaying,
    launchStatus,
    readLaunchLog,
    loadSettings,
    setLaunchState(next: LaunchStatus) {
      launchState = next;
    },
  };
}

async function openNativeApp(harness: ReturnType<typeof createHarness>) {
  window.localStorage.setItem("sobia.install.v1", ROOT);
  render(<App bridge={harness.bridge} />);
  await screen.findByText(/Tune the picture/);
}

describe("official LMB launch flow", () => {
  beforeEach(() => {
    resetDemoSession();
    window.localStorage.clear();
    // Existing lifecycle tests keep the window open to observe status/reloads.
    window.localStorage.setItem("sobia.closeOnLaunch.v1", "false");
  });

  it("launches through the bridge, locks editing while running, and reloads after a clean exit", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);

    await user.click(screen.getByRole("button", { name: "Play via LMB" }));
    expect(harness.startLaunch).toHaveBeenCalledWith(ROOT);
    expect(await screen.findByText("Starting LMB…")).toBeVisible();
    expect(screen.getByRole("button", { name: /Change LMB folder/ })).toBeDisabled();

    const nav = screen.getByRole("navigation", { name: "LMB settings" });
    await user.click(within(nav).getByRole("button", { name: "Display & HDR" }));
    expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toBeDisabled();

    await waitFor(() => expect(harness.launchStatus).toHaveBeenCalled(), { timeout: 2500 });
    expect(await screen.findByText("LMB is running")).toBeVisible();
    const loadsWhileStarting = harness.loadSettings.mock.calls.length;
    expect(loadsWhileStarting).toBeGreaterThanOrEqual(2);

    harness.setLaunchState({
      phase: "exited",
      exitCode: 0,
      error: null,
      root: ROOT,
    });
    await waitFor(() => expect(harness.launchStatus.mock.calls.length).toBeGreaterThanOrEqual(2), {
      timeout: 3500,
    });

    expect(await screen.findByText("Ready to launch")).toBeVisible();
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeEnabled();
    expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toBeEnabled();
    expect(harness.loadSettings.mock.calls.length).toBeGreaterThan(loadsWhileStarting);
    expect(await screen.findByText("LMB closed. Settings reloaded from disk.")).toBeVisible();
  });

  it("shows a failed launch and reveals only a bounded known log excerpt on request", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));
    await waitFor(() => expect(harness.launchStatus).toHaveBeenCalled(), { timeout: 2500 });

    harness.setLaunchState({
      phase: "failed",
      exitCode: 17,
      error: "LMB exited with code 17. Check the launch log for the cause.",
      root: ROOT,
    });
    const problem = await screen.findByRole("alert", { name: "Launch problem" }, { timeout: 3500 });
    expect(problem).toHaveTextContent("LMB exited with code 17");

    await user.click(within(problem).getByRole("button", { name: /Show log excerpt/ }));
    expect(harness.readLaunchLog).toHaveBeenCalledWith(ROOT);
    expect(await within(problem).findByText(/the synthetic fixture rejected/)).toBeVisible();
    expect(within(problem).getByText("logs/play.log.err")).toBeVisible();
    expect(within(problem).getByText(/never uploaded/)).toBeVisible();

    await user.click(within(problem).getByRole("button", { name: "Dismiss launch problem" }));
    expect(screen.queryByRole("alert", { name: "Launch problem" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeEnabled();
  });

  it("recovers to an editable overview when starting the launcher fails", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    harness.startLaunch.mockRejectedValueOnce({
      code: "launchFailed",
      message: "Sobia could not start LMB's headless launcher: access denied",
    });
    await openNativeApp(harness);
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));

    const problem = await screen.findByRole("alert", { name: "Launch problem" });
    expect(problem).toHaveTextContent("access denied");
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeEnabled();
    expect(screen.getByRole("button", { name: /Change LMB folder/ })).toBeEnabled();
    expect(harness.launchStatus).toHaveBeenCalledTimes(1); // boot state check only
  });

  it("adds peak brightness to the HDR studio and captures the active main display value", async () => {
    const harness = createHarness();
    harness.bridge.detectHdrDisplay = vi.fn(async () => ({
      peakNits: 1000,
      maxFullFrameNits: 900,
      displayName: "\\\\?\\DISPLAY#SYNTHETIC_PRIMARY",
      hdrActive: true,
    }));
    const user = userEvent.setup();
    await openNativeApp(harness);
    expect(
      await screen.findByText("Peak brightness captured from main display · 1000 nits"),
    ).toBeVisible();

    const nav = screen.getByRole("navigation", { name: "LMB settings" });
    await user.click(within(nav).getByRole("button", { name: "Display & HDR" }));
    const peakControls = await screen.findAllByRole("spinbutton", { name: "HDR peak brightness" });
    expect(peakControls).toHaveLength(1);
    expect(peakControls[0]).toHaveValue(1000);
    expect(screen.getByText("Captured · display")).toBeVisible();
    expect(screen.getByText(/Main display reports/)).toHaveTextContent("1000 nits");
  });

  it("does not capture an SDR desktop reading as an HDR peak while HDR is off", async () => {
    const harness = createHarness();
    harness.bridge.detectHdrDisplay = vi.fn(async () => ({
      peakNits: null,
      maxFullFrameNits: null,
      displayName: "\\\\.\\DISPLAY1",
      hdrActive: false,
    }));
    const user = userEvent.setup();
    await openNativeApp(harness);
    const nav = screen.getByRole("navigation", { name: "LMB settings" });
    await user.click(within(nav).getByRole("button", { name: "Display & HDR" }));
    expect(
      await screen.findByText(
        "Windows HDR is off. Peak is captured automatically while HDR is active.",
      ),
    ).toBeVisible();
    expect(screen.getAllByRole("spinbutton", { name: "HDR peak brightness" })).toHaveLength(1);
    expect(screen.getByRole("spinbutton", { name: "HDR peak brightness" })).toHaveValue(1532);
    expect(
      screen.queryByText(/Peak brightness captured from main display/),
    ).not.toBeInTheDocument();
  });

  it("re-attaches to a running managed launch after the renderer boots again", async () => {
    const harness = createHarness();
    harness.setLaunchState({ phase: "running", exitCode: null, error: null, root: ROOT });
    const user = userEvent.setup();
    await openNativeApp(harness);

    expect(await screen.findByText("LMB is running")).toBeVisible();
    expect(await screen.findByRole("button", { name: "Running via LMB" })).toBeDisabled();
    const nav = screen.getByRole("navigation", { name: "LMB settings" });
    await user.click(within(nav).getByRole("button", { name: "Display & HDR" }));
    expect(screen.getByRole("spinbutton", { name: "Scene paper white" })).toBeDisabled();
    expect(harness.startLaunch).not.toHaveBeenCalled();

    harness.setLaunchState({ phase: "exited", exitCode: 0, error: null, root: ROOT });
    expect(await screen.findByText("Ready to launch", {}, { timeout: 3500 })).toBeVisible();
    expect(screen.getByRole("button", { name: "Play via LMB" })).toBeEnabled();
  });

  it("treats a launchInProgress refusal as reattachment rather than a terminal failure", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);
    harness.setLaunchState({ phase: "running", exitCode: null, error: null, root: ROOT });
    harness.startLaunch.mockRejectedValueOnce({
      code: "launchInProgress",
      message: "already running",
    });
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));

    expect(
      await screen.findByText("LMB is already running. Reattached to its session."),
    ).toBeVisible();
    expect(await screen.findByRole("button", { name: "Running via LMB" })).toBeDisabled();
    expect(screen.queryByRole("alert", { name: "Launch problem" })).not.toBeInTheDocument();
  });

  it("keeps the edit lock and retries when a launchInProgress status lookup fails", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);
    harness.setLaunchState({ phase: "running", exitCode: null, error: null, root: ROOT });
    harness.startLaunch.mockRejectedValueOnce({
      code: "launchInProgress",
      message: "already running",
    });
    harness.launchStatus.mockRejectedValueOnce(new Error("status temporarily unavailable"));
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));

    expect(
      await screen.findByText("LMB appears to be running. Checking its status…"),
    ).toBeVisible();
    const nav = screen.getByRole("navigation", { name: "LMB settings" });
    await user.click(within(nav).getByRole("button", { name: "Display & HDR" }));
    expect(await screen.findByRole("spinbutton", { name: "Scene paper white" })).toBeDisabled();
    expect(await screen.findByRole("button", { name: "Running via LMB" })).toBeDisabled();
    expect(screen.queryByRole("alert", { name: "Launch problem" })).not.toBeInTheDocument();
  });

  it("treats a failed boot status lookup as unknown-running until polling confirms", async () => {
    const harness = createHarness();
    harness.setLaunchState({ phase: "running", exitCode: null, error: null, root: ROOT });
    harness.launchStatus.mockRejectedValueOnce(new Error("status temporarily unavailable"));
    await openNativeApp(harness);

    expect(await screen.findByText("LMB is running")).toBeVisible();
    expect(await screen.findByRole("button", { name: "Running via LMB" })).toBeDisabled();
    expect(screen.queryByRole("alert", { name: "Launch problem" })).not.toBeInTheDocument();
  });

  it("frees Sobia's window after the launch grace period when auto-close is enabled", async () => {
    window.localStorage.setItem("sobia.closeOnLaunch.v1", "true");
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));
    await waitFor(() => expect(harness.startLaunch).toHaveBeenCalledWith(ROOT));
    expect(harness.closeWhilePlaying).not.toHaveBeenCalled();
    await waitFor(() => expect(harness.closeWhilePlaying).toHaveBeenCalledOnce(), {
      timeout: 3500,
    });
  });

  it("keeps the window open for live status when auto-close is disabled", async () => {
    const harness = createHarness();
    const user = userEvent.setup();
    await openNativeApp(harness);
    await user.click(screen.getByRole("button", { name: "Play via LMB" }));
    expect(await screen.findByText("LMB is running")).toBeVisible();
    await new Promise((resolve) => window.setTimeout(resolve, 1800));
    expect(harness.closeWhilePlaying).not.toHaveBeenCalled();
  });
});
