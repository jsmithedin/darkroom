import { screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { renderApp } from "../test/render";
import { Breakdown } from "./Breakdown";

const rows = Array.from({ length: 10 }, (_, i) => ({ id: `f${i + 1}`, name: `Film ${i + 1}`, count: 20 - i }));

it("shows the first few and the rest on request", async () => {
  const { user } = renderApp(<Breakdown title="Films" rows={rows} limit={8} />);
  expect(screen.getAllByRole("listitem")).toHaveLength(8);
  await user.click(screen.getByRole("button", { name: "Show all 10" }));
  expect(screen.getAllByRole("listitem")).toHaveLength(10);
  await user.click(screen.getByRole("button", { name: "Show fewer" }));
  expect(screen.getAllByRole("listitem")).toHaveLength(8);
});

it("has no button when everything fits", () => {
  renderApp(<Breakdown title="Films" rows={rows.slice(0, 8)} limit={8} />);
  expect(screen.getAllByRole("listitem")).toHaveLength(8);
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("links names when asked", () => {
  renderApp(<Breakdown title="Films" rows={rows} link={(r) => `/rolls?film=${r.id}`} />);
  expect(screen.getByRole("link", { name: "Film 1" })).toHaveAttribute("href", "/rolls?film=f1");
});
