import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { SettingView } from "../lib/types";
import { SettingControl } from "./SettingControl";

const unsetRawBoolean: SettingView = {
  id: "raw_block.synthetic_switch",
  path: ["raw_block", "synthetic_switch"],
  label: "Synthetic raw switch",
  description: "Synthetic test setting.",
  kind: "boolean",
  value: null,
  baseline: null,
  modified: false,
  editable: true,
  unit: null,
  min: null,
  max: null,
  step: null,
  options: [],
  when: null,
  source: "raw",
  presetOwned: false,
};

function renderControl(setting: SettingView, disabled = false) {
  const onChange = vi.fn();
  render(
    <div>
      <span id="setting-label">{setting.label}</span>
      <span id="setting-description">{setting.description}</span>
      <SettingControl
        setting={setting}
        labelId="setting-label"
        descriptionId="setting-description"
        disabled={disabled}
        onChange={onChange}
      />
    </div>,
  );
  return onChange;
}

describe("SettingControl unset raw booleans", () => {
  it("keeps a read-only unset value visibly distinct from Off", () => {
    renderControl({ ...unsetRawBoolean, editable: false }, true);
    const select = screen.getByRole("combobox", { name: "Synthetic raw switch" });
    expect(select).toHaveValue("");
    expect(select).toBeDisabled();
    expect(screen.getByText("Unset")).toBeVisible();
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
  });

  it("lets an editable unset value choose explicit On or Off", async () => {
    const user = userEvent.setup();
    const onChange = renderControl(unsetRawBoolean);
    const select = screen.getByRole("combobox", { name: "Synthetic raw switch" });
    await user.selectOptions(select, "true");
    expect(onChange).toHaveBeenCalledWith(true);
  });
});
