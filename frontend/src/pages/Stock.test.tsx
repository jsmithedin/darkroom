import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import { Stock } from "./Stock";

const film = (id: string, name: string, type: string) => ({ id, name, type });
const fmt = (id: string, name: string) => ({ id, name });

const rows = [
  { film: film("f1", "Tri-X", "bw"), format: fmt("m35", "35mm"), rolls: 5 },
  { film: film("f2", "HP5", "bw"), format: fmt("m120", "120"), rolls: 0 },
  { film: film("f3", "Portra 400", "colour"), format: fmt("m120", "120"), rolls: 3 },
  { film: film("f4", "Velvia", "slide"), format: fmt("m35", "35mm"), rolls: 2 },
];

const spool = {
  id: "b1",
  label: "Bulk 1",
  film: film("f5", "Fomapan 100", "bw"),
  length_mm: 17000,
  left_mm: 7300,
  exposures_left: 185,
};

let low: unknown[] = [];
let api: MockApi;
beforeEach(() => {
  low = [];
  api = installMockApi({
    refs: {
      films: [
        { id: "f1", name: "Tri-X", archived_at: null },
        { id: "f3", name: "Portra 400", archived_at: null },
      ],
      formats: [
        { id: "m35", name: "35mm", archived_at: null },
        { id: "m120", name: "120", archived_at: null },
      ],
    },
    handler: (url, method) => {
      if (url.startsWith("/api/stock?") || url === "/api/stock") {
        const all = url.includes("include_zero=true");
        return reply(all ? rows : rows.filter((r) => r.rolls !== 0));
      }
      if (url.startsWith("/api/bulk-rolls")) {
        return reply([
          spool,
          { ...spool, id: "b2", label: "Bulk 2", film: rows[2].film, left_mm: 500, exposures_left: 8 },
        ]);
      }
      if (url === "/api/stats/low-stock") return reply(low);
      if (url === "/api/stock-adjustments" && method === "POST") return reply({ id: "adj" }, 201);
      return undefined;
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

it("groups by type and hides zero rows by default", async () => {
  renderApp(<Stock />);
  const bw = await screen.findByRole("region", { name: "Black and white" });
  expect(within(bw).getByText("Tri-X")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Colour" })).getByText("Portra 400")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Slide" })).getByText("Velvia")).toBeInTheDocument();
  expect(screen.queryByText("HP5")).not.toBeInTheDocument();
});

it("shows empty rows on request", async () => {
  const { user } = renderApp(<Stock />);
  await screen.findByText("Tri-X");
  await user.click(screen.getByRole("button", { name: "Filter" }));
  await user.click(screen.getByRole("checkbox", { name: "Show empty" }));
  expect(await screen.findByText("HP5")).toBeInTheDocument();
  expect(api.calls.some((c) => c.url.includes("include_zero=true"))).toBe(true);
});

it("shows a meter for each unfinished bulk spool", async () => {
  renderApp(<Stock />);
  const bulk = await screen.findByRole("region", { name: "Bulk film (35mm)" });
  expect(within(bulk).getByText("Bulk 1")).toBeInTheDocument();
  expect(within(bulk).getByText(/185 exposures left/)).toBeInTheDocument();
  expect(within(bulk).getAllByRole("meter")).toHaveLength(2);
});

it("recounts an individual roll from the format-filtered list", async () => {
  const { user } = renderApp(<Stock />);
  const bw = await screen.findByRole("region", { name: "Black and white" });
  await user.click(screen.getByRole("button", { name: "Filter" }));
  await user.selectOptions(screen.getByLabelText("Roll format"), "m35");
  await user.click(within(bw).getByRole("button", { name: "Recount Tri-X 35mm, 5 rolls" }));

  const form = await screen.findByRole("form", { name: "Recount stock" });
  await waitFor(() => expect(within(form).getByLabelText("Film")).toHaveValue("f1"));
  expect(within(form).getByLabelText("Format")).toHaveValue("m35");
  await user.type(within(form).getByLabelText("Rolls you actually have"), "7");
  await user.click(within(form).getByRole("button", { name: "Save recount" }));

  await waitFor(() => expect(screen.queryByRole("form", { name: "Recount stock" })).not.toBeInTheDocument());
  const post = api.calls.find((c) => c.url === "/api/stock-adjustments")!;
  expect(post.body).toMatchObject({ film_id: "f1", format_id: "m35", counted: 7 });
});

it("opens the recount form from a link on a refused write", async () => {
  renderApp(<Stock />, "/stock?recount=f3:m120");
  const form = await screen.findByRole("form", { name: "Recount stock" });
  await waitFor(() => expect(within(form).getByLabelText("Film")).toHaveValue("f3"));
  expect(within(form).getByLabelText("Format")).toHaveValue("m120");
});

it("combines filters and limits the format filter to individual rolls", async () => {
  const { user } = renderApp(<Stock />);
  await screen.findByText("Tri-X");
  await user.click(screen.getByRole("button", { name: "Filter" }));
  await user.selectOptions(screen.getByLabelText("Roll format"), "m35");
  await user.selectOptions(screen.getByLabelText("Film type"), "colour");
  expect(screen.getByText("No individual rolls match your filters.")).toBeVisible();
  expect(screen.getByText("Bulk 2")).toBeVisible();
  expect(screen.queryByText("Bulk 1")).toBeNull();
  await user.selectOptions(screen.getByLabelText("Roll format"), "");
  await user.type(screen.getByLabelText("Film name"), " PORTRA ");
  expect(screen.getAllByText("Portra 400")).toHaveLength(2);
  await user.type(screen.getByLabelText("Film name"), "x");
  expect(screen.getByText("No bulk film matches your filters.")).toBeVisible();
  expect(screen.getByText("No individual rolls match your filters.")).toBeVisible();
});

it("sorts across film types and orders bulk spools independently", async () => {
  const { user } = renderApp(<Stock />);
  await screen.findByText("Tri-X");
  await user.click(screen.getByRole("button", { name: "Filter" }));
  const sort = screen.getByLabelText("Sort rolls");
  for (const [order, expected] of [
    ["fewest", ["Velvia", "Portra 400", "Tri-X"]],
    ["most", ["Tri-X", "Portra 400", "Velvia"]],
    ["name", ["Portra 400", "Tri-X", "Velvia"]],
  ] as const) {
    await user.selectOptions(sort, order);
    const rolls = screen.getByRole("region", { name: "Individual rolls" });
    const items = within(rolls).getAllByRole("listitem");
    expect(items.map((item) => item.querySelector("strong")?.textContent)).toEqual(expected);
  }
  await user.selectOptions(screen.getByLabelText("Sort bulk film"), "remaining");
  const bulk = screen.getByRole("region", { name: "Bulk film (35mm)" });
  expect(within(bulk).getAllByRole("listitem")[0]).toHaveTextContent("Bulk 2");
});

it("explains each low-stock film with its roll count and recent usage", async () => {
  low = [
    {
      film: film("f2", "HP5", "bw"),
      format: fmt("m120", "120"),
      rolls_remaining: 0,
      rolls_developed: 6,
      window_days: 90,
      days_of_stock: 0,
      on_bulk_spool: false,
    },
  ];
  renderApp(<Stock />);
  const panel = await screen.findByRole("region", { name: "Running low" });
  expect(within(panel).getByText("HP5")).toBeInTheDocument();
  expect(within(panel).getByText(/0 rolls left\. 6 rolls developed in the last 90 days/)).toBeInTheDocument();
  // HP5 has zero stock, which the normal list hides, but it is still flagged
  expect(within(panel).getByText(/about 0 days of stock/)).toBeInTheDocument();
});

it("shows nothing when no film is running low", async () => {
  renderApp(<Stock />);
  await screen.findByText("Tri-X");
  expect(screen.queryByRole("region", { name: "Running low" })).toBeNull();
});

it("words a negative balance, one roll and a bulk spool, and links to a purchase", async () => {
  low = [
    {
      film: film("f2", "HP5", "bw"),
      format: fmt("m35", "35mm"),
      rolls_remaining: -2,
      rolls_developed: 1,
      window_days: 90,
      days_of_stock: 0,
      on_bulk_spool: true,
    },
  ];
  renderApp(<Stock />);
  const panel = await screen.findByRole("region", { name: "Running low" });
  expect(within(panel).getByText(/None left \(2 short\)\. 1 roll developed/)).toBeInTheDocument();
  expect(within(panel).getByText(/bulk film on a spool/)).toBeInTheDocument();
  expect(within(panel).getByRole("link", { name: "Record a purchase" })).toHaveAttribute(
    "href",
    "/purchases?film=f2&format=m35",
  );
});

it("says so when low stock cannot be checked", async () => {
  api.handler = () => reply({ detail: "nope" }, 500);
  renderApp(<Stock />);
  expect(await screen.findByText(/Could not check for low stock/)).toBeInTheDocument();
});

it("splits a film type by format, and marks the films that are running low", async () => {
  low = [
    {
      film: film("f1", "Tri-X", "bw"),
      format: fmt("m35", "35mm"),
      rolls_remaining: 5,
      rolls_developed: 20,
      window_days: 90,
      days_of_stock: 22,
      on_bulk_spool: false,
    },
  ];
  const { user } = renderApp(<Stock />);
  expect(await screen.findByRole("button", { name: "Recount Tri-X 35mm, 5 rolls, low" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Filter" }));
  await user.click(screen.getByRole("checkbox", { name: "Show empty" }));
  await screen.findByText("HP5");
  const bw = screen.getByRole("region", { name: "Black and white" });
  expect(within(bw).getAllByRole("heading").map((h) => h.textContent)).toEqual(["Black and white", "35mm", "120"]);
  expect(within(bw).getByRole("button", { name: "Recount HP5 120, 0 rolls" })).toBeInTheDocument();
});

it("keeps the filters behind a button that counts the ones in use", async () => {
  const { user } = renderApp(<Stock />);
  await screen.findByText("Tri-X");
  const button = screen.getByRole("button", { name: "Filter" });
  expect(screen.getByLabelText("Film name")).not.toBeVisible();
  await user.click(button);
  expect(button).toHaveAttribute("aria-expanded", "true");
  await user.type(screen.getByLabelText("Film name"), "tri");
  await user.click(button);
  expect(screen.getByLabelText("Film name")).not.toBeVisible();
  expect(button).toHaveTextContent("Filter1");
});

it("closes the recount on Escape or Cancel without saving", async () => {
  const { user } = renderApp(<Stock />);
  await screen.findByText("Tri-X");
  for (const close of ["cancel", "Escape"]) {
    await user.click(screen.getByRole("button", { name: "Recount Tri-X 35mm, 5 rolls" }));
    const sheet = screen.getByRole("dialog", { name: "Recount" });
    expect(within(sheet).getByText("Darkroom has 5 rolls of this.")).toBeInTheDocument();
    // the film is already chosen, so the count is what is left to do
    await waitFor(() => expect(within(sheet).getByLabelText("Rolls you actually have")).toHaveFocus());
    if (close === "cancel") await user.click(within(sheet).getByRole("button", { name: "Cancel" }));
    else await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  }
  expect(api.calls.some((c) => c.method === "POST")).toBe(false);
});
