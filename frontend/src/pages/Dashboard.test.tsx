import { screen, within } from "@testing-library/react";
import { useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderApp } from "../test/render";
import { installStatsApi } from "../test/stats";
import { Dashboard } from "./Dashboard";

beforeEach(() => {
  // The period it opens on depends on the month.
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-28T12:00:00") });
  installStatsApi();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function Address() {
  const { search } = useLocation();
  return <output aria-label="address">{search}</output>;
}

it("opens This year, and ignores values it does not know", async () => {
  renderApp(<Dashboard />, "/dashboard?tab=x&period=y");
  expect(screen.getByRole("tab", { name: "This year" })).toHaveAttribute("aria-selected", "true");
  expect(await screen.findByText("60 rolls in 2026, 1 more than at this point in 2025")).toBeInTheDocument();
});

it("opens the tab named in the address", async () => {
  renderApp(<Dashboard />, "/dashboard?tab=past");
  expect(screen.getByRole("tab", { name: "Past years" })).toHaveAttribute("aria-selected", "true");
  const spend = await screen.findByRole("region", { name: "Spend" });
  expect(await within(spend).findByText("£26.55")).toBeInTheDocument();
});

it("keeps the tab and the period in the address", async () => {
  const { user } = renderApp(<><Dashboard /><Address /></>, "/dashboard");
  await user.click(await screen.findByRole("button", { name: "Last 12 months" }));
  expect(screen.getByLabelText("address")).toHaveTextContent("?period=last12");
  await user.click(screen.getByRole("tab", { name: "Past years" }));
  expect(screen.getByLabelText("address")).toHaveTextContent("?period=last12&tab=past");
  await user.click(screen.getByRole("tab", { name: "This year" }));
  await user.click(await screen.findByRole("button", { name: "Calendar year" }));
  expect(screen.getByLabelText("address")).toBeEmptyDOMElement();
});
