import { focusManager } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import { Route, Routes } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setCsrfToken, setUnauthorizedHandler } from "../api/client";
import { renderApp } from "../test/render";
import { AppShell } from "./AppShell";

/** `/api/me` answers with whatever `status` currently says; 0 means no network. */
function server() {
  const state = { status: 200, calls: 0 };
  vi.stubGlobal("fetch", async () => {
    state.calls += 1;
    if (state.status === 0) throw new TypeError("Failed to fetch");
    const body = state.status === 200 ? { email: "a@b.c", name: "A", csrf_token: "t" } : {};
    return new Response(JSON.stringify(body), { status: state.status });
  });
  return state;
}

const show = (route = "/") =>
  renderApp(
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<input aria-label="draft" />} />
        <Route path="*" element={<p>another page</p>} />
      </Route>
    </Routes>,
    route,
  );

afterEach(() => {
  focusManager.setFocused(undefined);
  setCsrfToken(null);
  vi.unstubAllGlobals();
});

describe("AppShell", () => {
  it("offers a retry when /api/me fails", async () => {
    const api = server();
    api.status = 500;
    const { user } = show();
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not reach Darkroom");
    expect(screen.queryByText(/redirecting/i)).not.toBeInTheDocument();
    api.status = 200;
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByLabelText("draft")).toBeInTheDocument();
  });

  it.each([500, 0])("keeps the page and typed values when a refetch fails (%i)", async (status) => {
    const api = server();
    const { user } = show();
    await user.type(await screen.findByLabelText("draft"), "half a roll");
    api.status = status;
    focusManager.setFocused(false);
    focusManager.setFocused(true);
    await waitFor(() => expect(api.calls).toBe(2));
    // let the failed result reach the component
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.getByLabelText("draft")).toHaveValue("half a roll");
  });

  it("says it is redirecting on a 401", async () => {
    const redirect = vi.fn();
    setUnauthorizedHandler(redirect);
    server().status = 401;
    show();
    expect(await screen.findByText(/redirecting to sign in/i)).toBeInTheDocument();
    expect(redirect).toHaveBeenCalled();
  });

  it("links to every section and marks the current one", async () => {
    server();
    show("/stock");
    const nav = await screen.findByRole("navigation", { name: "Main" });
    expect(within(nav).getAllByRole("link").map((a) => a.textContent)).toEqual([
      "Log", "History", "Stock", "Stats",
      "Purchases", "Dev times", "Inventory", "Reference", "Activity", "Settings",
    ]);
    expect(within(nav).getByRole("link", { current: "page" })).toHaveTextContent("Stock");
    expect(within(nav).getByRole("button", { name: "More" })).not.toHaveClass("active");
  });

  it("opens More, and closes it on Escape, on a tap outside and on choosing a section", async () => {
    server();
    const { user } = show();
    const more = await screen.findByRole("button", { name: "More" });
    const sheet = () => screen.queryByRole("dialog", { name: "More" });
    expect(sheet()).not.toBeInTheDocument();

    await user.click(more);
    expect(within(sheet()!).getAllByRole("link").map((a) => a.textContent)).toEqual([
      "Purchases", "Dev times", "Inventory", "Reference", "Activity", "Settings",
    ]);
    expect(within(sheet()!).getByRole("button", { name: "Sign out" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(sheet()).not.toBeInTheDocument();
    await waitFor(() => expect(more).toHaveFocus());

    await user.click(more);
    await user.click(document.querySelector("[data-slot=dialog-overlay]")!);
    expect(sheet()).not.toBeInTheDocument();

    await user.click(more);
    await user.click(within(sheet()!).getByRole("link", { name: "Purchases" }));
    expect(screen.getByText("another page")).toBeInTheDocument();
    expect(sheet()).not.toBeInTheDocument();
    // Purchases is not on the bottom bar, so More stands in for it.
    expect(more).toHaveClass("active");
  });

  it("closes More when the section is the one already open", async () => {
    server();
    const { user } = show("/purchases");
    await user.click(await screen.findByRole("button", { name: "More" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("link", { current: "page" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("keeps the focus inside More", async () => {
    server();
    const { user } = show();
    await user.click(await screen.findByRole("button", { name: "More" }));
    for (let i = 0; i < 9; i++) {
      await user.tab();
      expect(screen.getByRole("dialog")).toContainElement(document.activeElement as HTMLElement);
    }
  });
});
