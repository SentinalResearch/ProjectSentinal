import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { installCommand, SetupGuideTab } from "./SetupGuideTab";

describe("installCommand", () => {
  it("downloads from this control over HTTPS", () => {
    expect(installCommand("https://sentinal-control.tail1234.ts.net")).toBe(
      "curl -fsSL https://sentinal-control.tail1234.ts.net/install.sh | sh",
    );
  });

  it("has no command for a plain-HTTP development origin", () => {
    expect(installCommand("http://100.93.101.56:5173")).toBeNull();
    expect(installCommand("http://localhost:5173")).toBeNull();
  });
});

describe("SetupGuideTab", () => {
  it("walks through install, connect and check, with this control's address", () => {
    render(<SetupGuideTab origin="https://sentinal-control.tail1234.ts.net" />);

    expect(screen.getByRole("heading", { name: "Set up a Machine" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /Install/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /Connect/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /Check/ })).toBeInTheDocument();

    expect(screen.getByText("curl -fsSL https://sentinal-control.tail1234.ts.net/install.sh | sh")).toBeInTheDocument();
    expect(screen.getByText("sentinal setup")).toBeInTheDocument();
    expect(screen.getByText("sentinal doctor")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy install command" })).toBeInTheDocument();
  });

  it("explains where the command comes from when this page is not the control's HTTPS address", () => {
    render(<SetupGuideTab origin="http://localhost:5173" />);

    expect(screen.getByText("curl -fsSL https://YOUR-CONTROL.ts.net/install.sh | sh")).toBeInTheDocument();
    expect(screen.getByText(/Open this page at your control's HTTPS address/)).toBeInTheDocument();
  });
});
