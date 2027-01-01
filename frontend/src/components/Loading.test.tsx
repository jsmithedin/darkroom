import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { Loading } from "./Loading";

const shapes = (root: HTMLElement) => root.querySelectorAll("[data-slot=skeleton]");

it("says it is loading, and keeps the grey shapes from screen readers", () => {
  const { container } = render(<Loading rows={2} />);
  expect(screen.getByText("Loading…")).toBeInTheDocument();
  expect(shapes(container)).toHaveLength(4); // two lines in each row
  for (const shape of shapes(container)) expect(shape.closest("[aria-hidden=true]")).not.toBeNull();
});

it("leaves room for a film box in each row", () => {
  const { container } = render(<Loading rows={2} boxed />);
  expect(shapes(container)).toHaveLength(6);
});
