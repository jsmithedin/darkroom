import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setCsrfToken, setUnauthorizedHandler } from "../api/client";
import type { RefItem } from "../api/reference";
import { renderApp } from "../test/render";
import { Inventory } from "./Inventory";

let cameras: RefItem[];
let lenses: RefItem[];
let patches: { url: string; body: unknown }[];

const reply = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

beforeEach(() => {
  setCsrfToken("csrf");
  setUnauthorizedHandler(() => {});
  patches = [];
  cameras = [
    { id: "c1", name: "Mamiya 645", archived_at: null, status: "owned", mount: "Mamiya 645" },
    { id: "c2", name: "Nikon FM2", archived_at: null, status: "owned", mount: "Nikon F" },
    { id: "c3", name: "Olympus XA", archived_at: null, status: "owned", mount: null, fixed_lens: true },
    { id: "c4", name: "Pentax MX", archived_at: "2026-01-01T00:00:00Z", status: "sold", mount: "Pentax K" },
  ];
  lenses = [
    {
      id: "l1", name: "Nikkor 28-85", archived_at: null, status: "owned", mount: "Nikon F",
      focal_min_mm: 28, focal_max_mm: 85, max_aperture: 3.5,
    },
    {
      id: "l2", name: "Nikkor 50", archived_at: null, status: "owned", mount: "Nikon F",
      focal_min_mm: 50, focal_max_mm: null, max_aperture: 1.4, notes: "Ai-s",
    },
  ];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init: RequestInit = {}) => {
      const method = init.method ?? "GET";
      const [path, query] = url.split("?");
      if (path === "/api/inventory" && method === "GET") {
        const status = new URLSearchParams(query).get("status");
        const pick = (items: RefItem[]) =>
          items.filter((i) => status === "all" || i.status === status);
        return reply({ cameras: pick(cameras), lenses: pick(lenses) });
      }
      const patch = path.match(/^\/api\/(cameras|lenses)\/(\w+)$/);
      if (patch && method === "PATCH") {
        const body = JSON.parse(init.body as string);
        patches.push({ url: path, body });
        const item = [...cameras, ...lenses].find((i) => i.id === patch[2])!;
        Object.assign(item, body, {
          archived_at: body.status === "owned" ? null : "2026-12-05T00:00:00Z",
        });
        return reply(item);
      }
      throw new Error(`unexpected ${method} ${url}`);
    }),
  );
});
afterEach(() => vi.unstubAllGlobals());

it("lists owned gear grouped by mount with counts and lens details", async () => {
  renderApp(<Inventory />);
  expect(await screen.findByText("3 cameras · 2 lenses")).toBeInTheDocument();
  expect(screen.queryByText("Pentax MX")).not.toBeInTheDocument();

  const cams = screen.getByRole("region", { name: "Cameras" });
  const groups = within(cams).getAllByRole("heading", { level: 3 }).map((h) => h.textContent);
  expect(groups).toEqual(["Mamiya 645", "Nikon F", "No mount recorded"]);
  expect(within(cams).getByText("Fixed lens")).toBeInTheDocument();

  const lensSection = screen.getByRole("region", { name: "Lenses" });
  expect(within(lensSection).getByText("28-85mm f/3.5")).toBeInTheDocument();
  expect(within(lensSection).getByText("50mm f/1.4 · Ai-s")).toBeInTheDocument();
});

it("filters by status and shows the status badge for all", async () => {
  const { user } = renderApp(<Inventory />);
  await screen.findByText("Nikon FM2");

  await user.selectOptions(screen.getByLabelText("Show"), "sold");
  expect(await screen.findByText("Pentax MX")).toBeInTheDocument();
  expect(screen.getByText("1 camera · 0 lenses")).toBeInTheDocument();
  expect(screen.queryByText("Nikon FM2")).not.toBeInTheDocument();

  await user.selectOptions(screen.getByLabelText("Show"), "all");
  expect(await screen.findByText("4 cameras · 2 lenses")).toBeInTheDocument();
  expect(screen.getByText("sold")).toBeInTheDocument();
});

it("marks an item sold, which drops it from the owned list", async () => {
  const { user } = renderApp(<Inventory />);
  await screen.findByText("Nikon FM2");

  await user.selectOptions(screen.getByLabelText("Status of Nikon FM2"), "sold");
  await waitFor(() => expect(screen.queryByText("Nikon FM2")).not.toBeInTheDocument());
  expect(patches).toEqual([{ url: "/api/cameras/c2", body: { status: "sold" } }]);
  expect(screen.getByText("2 cameras · 2 lenses")).toBeInTheDocument();
});

it("shows a refused change", async () => {
  vi.mocked(fetch).mockImplementationOnce(async () =>
    reply({ cameras: [cameras[0]], lenses: [] }),
  );
  vi.mocked(fetch).mockImplementationOnce(async () => reply({ detail: "Nope." }, 409));
  const { user } = renderApp(<Inventory />);
  await user.selectOptions(await screen.findByLabelText("Status of Mamiya 645"), "broken");
  expect(await screen.findByRole("alert")).toHaveTextContent("Nope.");
});
