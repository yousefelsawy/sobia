import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import App from "./App";

describe("Sobia foundation", () => {
  it("renders the product identity and stays honest about readiness", () => {
    render(<App />);
    const heading = screen.getByRole("heading", { level: 1 });
    expect(heading).toBeVisible();
    expect(heading).toHaveTextContent(/made calm/i);
    expect(screen.getAllByText("Sobia").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: /choose lmb folder/i })).toBeDisabled();
  });
});
