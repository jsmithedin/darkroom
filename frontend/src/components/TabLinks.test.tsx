import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { expect, it } from "vitest";
import { TabLinks } from "./TabLinks";

it("marks only the page you are on, not the one whose address it starts with", () => {
  render(
    <MemoryRouter initialEntries={["/settings/bulk"]}>
      <TabLinks
        label="Settings sections"
        links={[
          { to: "/settings", label: "Access tokens" },
          { to: "/settings/bulk", label: "Bulk film" },
        ]}
      />
    </MemoryRouter>,
  );
  expect(screen.getByRole("link", { name: "Bulk film" })).toHaveAttribute("aria-current", "page");
  expect(screen.getByRole("link", { name: "Access tokens" })).not.toHaveAttribute("aria-current");
});
