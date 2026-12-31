import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { Choice } from "./Choice";

function Example() {
  const [value, setValue] = useState<"a" | "b">("a");
  return (
    <Choice
      label="View"
      options={[
        { value: "a", text: "Monthly" },
        { value: "b", text: "Running total" },
      ]}
      value={value}
      onChange={setValue}
    />
  );
}

it("always has exactly one pressed", async () => {
  const user = userEvent.setup();
  render(<Example />);
  const [a, b] = screen.getAllByRole("button");
  await user.click(a);
  expect(a).toHaveAttribute("aria-pressed", "true");
  await user.click(b);
  expect(a).toHaveAttribute("aria-pressed", "false");
  expect(b).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("group", { name: "View" })).toBeInTheDocument();
});
