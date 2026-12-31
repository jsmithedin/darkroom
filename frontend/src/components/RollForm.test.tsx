import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import type { LoadedRoll } from "../api/loaded";
import type { Roll } from "../api/rolls";
import { RollForm } from "./RollForm";

const ref = (id: string, name: string, extra: object = {}) => ({
  id,
  name,
  archived_at: null,
  ...extra,
});

let api: MockApi;

beforeEach(() => {
  localStorage.clear();
  api = installMockApi({
    refs: {
      cameras: [ref("cam1", "Nikon FM2"), ref("cam2", "Olympus XA"), ref("cam3", "Leica M3"), ref("cam4", "Pentax MX")],
      lenses: [ref("len1", "50mm f/1.8"), ref("len2", "35mm f/2")],
      formats: [ref("f35", "35mm"), ref("f120", "120")],
      films: [
        ref("film1", "Tri-X", { type: "bw", box_iso: 400 }),
        ref("film2", "Portra 160", { type: "colour", box_iso: 160 }),
      ],
      developers: [ref("dev1", "HC-110"), ref("dev2", "Rodinal")],
      filters: [ref("fil1", "Yellow")],
    },
    lastRolls: {
      cam1: {
        id: "old",
        lenses: [{ id: "len2", name: "35mm f/2" }],
        format: { id: "f120", name: "120" },
      },
      cam2: { id: "old2", lenses: [], format: { id: "f35", name: "35mm" } },
      cam3: {
        id: "old3",
        lenses: [
          { id: "len1", name: "50mm f/1.8" },
          { id: "len2", name: "35mm f/2" },
        ],
        format: { id: "f35", name: "35mm" },
      },
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

function renderForm() {
  return renderApp(<RollForm />).user;
}

/** Wait for the reference lists to load, then pick options by label. */
async function choose(user: Awaited<ReturnType<typeof renderApp>>["user"], label: string, option: string) {
  const select = screen.getByLabelText(label);
  await waitFor(() => expect(screen.getByRole("option", { name: option })).toBeInTheDocument());
  await user.selectOptions(select, option);
}

it("picking a camera fills lens and format from its last roll", async () => {
  const user = renderForm();
  await choose(user, "Camera", "Nikon FM2");

  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));
  expect(screen.getByLabelText("Format")).toHaveValue("f120");
});

it("a fixed-lens camera's last roll sets the lens to N/A", async () => {
  const user = renderForm();
  await choose(user, "Camera", "Nikon FM2");
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));

  await choose(user, "Camera", "Olympus XA");
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue(""));
  expect(screen.getByLabelText("Format")).toHaveValue("f35");
});

it("a camera with no rolls leaves lens and format alone", async () => {
  const user = renderForm();
  await choose(user, "Format", "35mm");
  await choose(user, "Camera", "Pentax MX");
  await waitFor(() => expect(api.calls.some((c) => c.url.endsWith("cam4/last-roll"))).toBe(true));
  expect(screen.getByLabelText("Format")).toHaveValue("f35");
});

it("a camera whose last roll used two lenses fills both", async () => {
  const user = renderForm();
  await choose(user, "Camera", "Leica M3");
  await waitFor(() => expect(screen.getByLabelText("Lens 2")).toHaveValue("len2"));
  expect(screen.getByLabelText("Lens")).toHaveValue("len1");
});

it("logs a roll shot with two lenses, and can remove one", async () => {
  const user = renderForm();
  expect(screen.queryByRole("button", { name: "Add another lens" })).not.toBeInTheDocument();
  await choose(user, "Lens", "50mm f/1.8");
  await user.click(screen.getByRole("button", { name: "Add another lens" }));
  await user.click(screen.getByRole("button", { name: "Add another lens" }));
  await user.selectOptions(screen.getByLabelText("Lens 2"), "35mm f/2");
  await user.click(screen.getByRole("button", { name: "Remove lens 3" }));
  expect(screen.queryByLabelText("Lens 3")).not.toBeInTheDocument();
  await choose(user, "Camera", "Pentax MX"); // no previous roll, so the lenses stay
  await waitFor(() => expect(api.calls.some((c) => c.url.endsWith("cam4/last-roll"))).toBe(true));
  await choose(user, "Format", "35mm");
  await choose(user, "Film", "Tri-X");
  await choose(user, "Developer", "HC-110");
  await user.click(screen.getByRole("button", { name: "Log roll" }));

  await screen.findByText("Roll logged.");
  const post = api.calls.find((c) => c.method === "POST")!;
  expect(post.body).toMatchObject({ lens_ids: ["len1", "len2"] });
});

it("picking a film sets EI to box ISO and updates stops live", async () => {
  const user = renderForm();
  await choose(user, "Film", "Tri-X");
  expect(screen.getByLabelText("EI")).toHaveValue("400");
  expect(screen.getByText("At box speed")).toHaveTextContent("(box ISO 400)");

  await user.clear(screen.getByLabelText("EI"));
  await user.type(screen.getByLabelText("EI"), "800");
  expect(screen.getByText("Pushed 1 stop")).toBeInTheDocument();

  await user.clear(screen.getByLabelText("EI"));
  await user.type(screen.getByLabelText("EI"), "250");
  expect(screen.getByText("Pulled 0.7 stops")).toBeInTheDocument();

  await choose(user, "Film", "Portra 160");
  expect(screen.getByLabelText("EI")).toHaveValue("160");
  expect(screen.getByText("At box speed")).toHaveTextContent("(box ISO 160)");
});

it("EI input accepts 12.5", async () => {
  const user = renderForm();
  await choose(user, "Film", "Tri-X");
  await user.clear(screen.getByLabelText("EI"));
  await user.type(screen.getByLabelText("EI"), "12.5");
  expect(screen.getByLabelText("EI")).toHaveValue("12.5");
  expect(screen.getByText("Pulled 5 stops")).toBeInTheDocument();
});

it("rejects an EI that is not a number, without calling the API", async () => {
  const user = renderForm();
  await choose(user, "Camera", "Leica M3");
  await choose(user, "Format", "35mm");
  await choose(user, "Developer", "HC-110");
  await choose(user, "Film", "Tri-X");
  await user.clear(screen.getByLabelText("EI"));
  await user.type(screen.getByLabelText("EI"), "fast");
  await user.click(screen.getByRole("button", { name: "Log roll" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("EI must be a positive number");
  expect(api.calls.some((c) => c.method === "POST")).toBe(false);
});

it("stock toggle is below the fold and defaults on", async () => {
  renderForm();
  const toggle = screen.getByRole("checkbox", { name: "Counts against stock" });
  expect(toggle).toBeChecked();
  // it comes after the fields people fill in, so it is below the fold on a phone
  for (const label of ["Camera", "Film", "EI", "Subject", "Notes"]) {
    const field = screen.getByLabelText(label);
    expect(field.compareDocumentPosition(toggle) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
});

it("after save keeps setup fields and clears subject, notes and dev time", async () => {
  const user = renderForm();
  await choose(user, "Camera", "Nikon FM2");
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));
  await choose(user, "Film", "Tri-X");
  await choose(user, "Developer", "HC-110");
  await user.type(screen.getByLabelText("Development time (min)"), "9.5");
  await user.type(screen.getByLabelText("Subject"), "Harbour");
  await user.type(screen.getByLabelText("Notes"), "Pushed");
  await user.click(screen.getByRole("button", { name: "Log roll" }));

  await screen.findByText("Roll logged.");
  const post = api.calls.find((c) => c.method === "POST")!;
  expect(post.body).toMatchObject({
    camera_id: "cam1",
    lens_ids: ["len2"],
    format_id: "f120",
    film_id: "film1",
    ei: 400,
    developer_id: "dev1",
    dev_time_min: 9.5,
    subject: "Harbour",
    notes: "Pushed",
    counts_against_stock: true,
  });

  // setup kept
  expect(screen.getByLabelText("Camera")).toHaveValue("cam1");
  expect(screen.getByLabelText("Lens")).toHaveValue("len2");
  expect(screen.getByLabelText("Format")).toHaveValue("f120");
  expect(screen.getByLabelText("Developer")).toHaveValue("dev1");
  // roll-specific fields cleared
  expect(screen.getByLabelText("Subject")).toHaveValue("");
  expect(screen.getByLabelText("Notes")).toHaveValue("");
  expect(screen.getByLabelText("Development time (min)")).toHaveValue("");
  expect(screen.getByLabelText("Film")).toHaveValue("");
  expect(screen.getByLabelText("EI")).toHaveValue("");

  // and remembered for next time
  expect(JSON.parse(localStorage.getItem("darkroom.setup")!)).toEqual({
    camera_id: "cam1",
    lens_ids: ["len2"],
    format_id: "f120",
    developer_id: "dev1",
  });
});

it("starts from the remembered setup", async () => {
  localStorage.setItem(
    "darkroom.setup",
    JSON.stringify({ camera_id: "cam2", lens_ids: [], format_id: "f35", developer_id: "dev2" }),
  );
  renderForm();
  await waitFor(() => expect(screen.getByLabelText("Camera")).toHaveValue("cam2"));
  expect(screen.getByLabelText("Format")).toHaveValue("f35");
  expect(screen.getByLabelText("Developer")).toHaveValue("dev2");
});

async function fillRoll(user: ReturnType<typeof renderForm>) {
  await choose(user, "Camera", "Pentax MX");
  await choose(user, "Format", "35mm");
  await choose(user, "Film", "Tri-X");
  await choose(user, "Developer", "HC-110");
  await user.type(screen.getByLabelText("Subject"), "harbour");
}

it("keeps a half-typed roll across a remount", async () => {
  const first = renderApp(<RollForm />);
  await fillRoll(first.user);
  first.unmount();

  renderForm();
  expect(screen.getByLabelText("Subject")).toHaveValue("harbour");
  expect(screen.getByLabelText("EI")).toHaveValue("400");
  expect(screen.getByText("(box ISO 400)")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByLabelText("Film")).toHaveValue("film1"));
});

it("forgets the draft once the roll is logged", async () => {
  const first = renderApp(<RollForm />);
  await fillRoll(first.user);
  await first.user.click(screen.getByRole("button", { name: "Log roll" }));
  expect(await screen.findByText("Roll logged.")).toBeInTheDocument();
  expect(localStorage.getItem("darkroom.draft")).toBeNull();
});

it("forgets the draft even if the form has gone before the save returns", async () => {
  const first = renderApp(<RollForm />);
  await fillRoll(first.user);
  await first.user.click(screen.getByRole("button", { name: "Log roll" }));
  first.unmount();
  await waitFor(() => expect(localStorage.getItem("darkroom.draft")).toBeNull());
});

it("can clear the draft", async () => {
  vi.spyOn(window, "confirm").mockReturnValue(true);
  const user = renderForm();
  expect(screen.queryByRole("button", { name: "Clear" })).not.toBeInTheDocument();
  await user.type(screen.getByLabelText("Subject"), "harbour");
  await user.click(screen.getByRole("button", { name: "Clear" }));
  expect(screen.getByLabelText("Subject")).toHaveValue("");
  expect(localStorage.getItem("darkroom.draft")).toBeNull();
});

it("ignores a damaged draft", () => {
  localStorage.setItem("darkroom.draft", "{not json");
  renderForm();
  expect(screen.getByLabelText("Subject")).toHaveValue("");
});

/** Stock: none of Tri-X in 35mm, three of Portra; five of Tri-X in 120. */
function serveStock() {
  const row = (film: string, format: string, rolls: number) => ({
    film: { id: film },
    format: { id: format },
    rolls,
  });
  api.handler = (url) =>
    url === "/api/stock" ? reply([row("film2", "f35", 3), row("film1", "f120", 5)]) : undefined;
}

const filmOptions = () =>
  within(screen.getByLabelText("Film"))
    .getAllByRole("option")
    .map((o) => o.textContent);

it("lists in-stock films first, with counts for the chosen format", async () => {
  serveStock();
  const user = renderForm();
  await screen.findByRole("option", { name: "Tri-X" });
  await choose(user, "Format", "35mm");
  await waitFor(() => expect(filmOptions()).toEqual(["Choose…", "Portra 160 (3)", "Tri-X"]));
  await choose(user, "Format", "120");
  await waitFor(() => expect(filmOptions()).toEqual(["Choose…", "Tri-X (5)", "Portra 160"]));
});

it("warns before saving a counted roll of a film with no stock", async () => {
  serveStock();
  const user = renderForm();
  await choose(user, "Format", "35mm");
  await choose(user, "Film", "Tri-X");
  expect(await screen.findByText(/No Tri-X 35mm in stock/)).toBeInTheDocument();
  await user.click(screen.getByRole("checkbox", { name: "Counts against stock" }));
  expect(screen.queryByText(/in stock/)).not.toBeInTheDocument();
  await user.click(screen.getByRole("checkbox", { name: "Counts against stock" }));
  await choose(user, "Format", "120");
  expect(screen.queryByText(/No Tri-X/)).not.toBeInTheDocument();
});

/** Past and reference times for Tri-X at 400 in HC-110. */
function serveDevTimes() {
  api.handler = (url) => {
    if (!url.startsWith("/api/dev-times?")) return undefined;
    const q = new URLSearchParams(url.split("?")[1]);
    if (q.get("film") !== "film1" || q.get("ei") !== "400" || q.get("developer") !== "dev1") {
      return reply([]);
    }
    return reply([
      {
        entries: [
          { roll_id: "a", dev_date: "2026-10-02", minutes: 9.5 },
          { roll_id: "b", dev_date: "2026-09-01", minutes: 8 },
        ],
        reference: { minutes: 10 },
      },
    ]);
  };
}

it("suggests the last and reference times, and tapping one fills the field", async () => {
  serveDevTimes();
  const user = renderForm();
  await choose(user, "Film", "Tri-X");
  expect(screen.queryByRole("button", { name: /min/ })).not.toBeInTheDocument();
  await choose(user, "Developer", "HC-110");

  await user.click(await screen.findByRole("button", { name: "Last time: 9.5 min" }));
  expect(screen.getByLabelText("Development time (min)")).toHaveValue("9.5");
  await user.click(screen.getByRole("button", { name: "Reference: 10 min" }));
  expect(screen.getByLabelText("Development time (min)")).toHaveValue("10");
});

it("suggests nothing for a combination never developed", async () => {
  serveDevTimes();
  const user = renderForm();
  await choose(user, "Film", "Portra 160");
  await choose(user, "Developer", "HC-110");
  await waitFor(() => expect(api.calls.some((c) => c.url.startsWith("/api/dev-times?"))).toBe(true));
  expect(screen.queryByRole("button", { name: /min/ })).not.toBeInTheDocument();
});

const year = new Date().getFullYear();
const loadedRoll: LoadedRoll = {
  id: "l1",
  camera: { id: "cam1", name: "Nikon FM2" },
  film: { id: "film1", name: "Tri-X", type: "bw", box_iso: 400 },
  format: { id: "f35", name: "35mm" },
  ei: 1600,
  loaded_on: `${year}-12-12`,
  finished_on: null,
  source: "bulk",
  counts_against_stock: true,
  notes: "gig",
  stops_vs_box: "+2",
};
const posted = () => api.calls.filter((c) => c.method === "POST").at(-1)?.body;
const stockBox = () => screen.queryByRole("checkbox", { name: "Counts against stock" });

it("developing a loaded roll hides the stock box", async () => {
  serveStock(); // no Tri-X 35mm left: this roll was the last one
  const { unmount } = renderApp(<RollForm start={loadedRoll} />);
  expect(screen.getByText("Already taken from stock when it was loaded.")).toBeInTheDocument();
  expect(stockBox()).not.toBeInTheDocument();
  await screen.findByRole("option", { name: "Portra 160 (3)" });
  expect(screen.queryByText(/No Tri-X/)).not.toBeInTheDocument();
  unmount();

  localStorage.clear();
  renderApp(<RollForm start={{ ...loadedRoll, counts_against_stock: false }} />);
  expect(screen.getByText("Not taken from stock.")).toBeInTheDocument();
  expect(stockBox()).not.toBeInTheDocument();
});

it("changing the camera while developing keeps the loaded roll's format", async () => {
  const { user } = renderApp(<RollForm start={{ ...loadedRoll, camera: { id: "cam2", name: "Olympus XA" } }} />);
  await choose(user, "Camera", "Nikon FM2"); // its last roll was 120
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));
  expect(screen.getByLabelText("Format")).toHaveValue("f35");
});

it("keeps the loaded roll across a remount", async () => {
  const first = renderApp(<RollForm start={loadedRoll} />);
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));
  first.unmount();

  const user = renderForm();
  expect(screen.getByText("Already taken from stock when it was loaded.")).toBeInTheDocument();
  await choose(user, "Developer", "HC-110");
  await user.click(screen.getByRole("button", { name: "Log roll" }));
  await screen.findByText("Roll logged.");
  expect(posted()).toMatchObject({ loaded_roll_id: "l1", ei: 1600 });
});

it("Clear lets go of the loaded roll", async () => {
  vi.spyOn(window, "confirm").mockReturnValue(true);
  const { user } = renderApp(<RollForm start={loadedRoll} />);
  await user.click(screen.getByRole("button", { name: "Clear" }));
  expect(stockBox()).toBeChecked();
  expect(localStorage.getItem("darkroom.draft")).toBeNull();
});

const offer = `This looks like the Tri-X loaded in the Nikon FM2 on 12 December.`;

async function fillByHand(user: ReturnType<typeof renderForm>) {
  await choose(user, "Camera", "Nikon FM2");
  await waitFor(() => expect(screen.getByLabelText("Lens")).toHaveValue("len2"));
  await choose(user, "Film", "Tri-X");
  await choose(user, "Developer", "HC-110");
}

it("offers the matching loaded roll", async () => {
  api.loaded = [{ ...loadedRoll }];
  const user = renderForm();
  await fillByHand(user);
  expect(screen.queryByText(/This looks like/)).not.toBeInTheDocument(); // still 120
  await choose(user, "Format", "35mm");
  await user.type(screen.getByLabelText("Subject"), "harbour");
  await user.type(screen.getByLabelText("Notes"), "mine");
  expect(await screen.findByText(offer)).toBeInTheDocument();

  await user.click(screen.getByRole("button", { name: "Use that roll" }));
  expect(screen.queryByText(offer)).not.toBeInTheDocument();
  expect(stockBox()).not.toBeInTheDocument();
  expect(screen.getByLabelText("Subject")).toHaveValue("harbour");
  expect(screen.getByLabelText("Notes")).toHaveValue("mine");
  // 400 was only the box speed filled in for them; the roll was loaded at 1600
  expect(screen.getByLabelText("EI")).toHaveValue("1600");

  await user.click(screen.getByRole("button", { name: "Log roll" }));
  await screen.findByText("Roll logged.");
  expect(posted()).toMatchObject({ loaded_roll_id: "l1", subject: "harbour", source: "bulk" });
});

it("using the loaded roll keeps an EI that was typed", async () => {
  api.loaded = [{ ...loadedRoll }];
  const user = renderForm();
  await fillByHand(user);
  await choose(user, "Format", "35mm");
  await user.clear(screen.getByLabelText("EI"));
  await user.type(screen.getByLabelText("EI"), "800");
  await user.click(await screen.findByRole("button", { name: "Use that roll" }));
  expect(screen.getByLabelText("EI")).toHaveValue("800");
  expect(screen.getByLabelText("Notes")).toHaveValue("gig");
});

it("offers a roll waiting to be developed before one still in the camera", async () => {
  api.loaded = [
    { ...loadedRoll, id: "in-camera", loaded_on: `${year}-10-01` },
    { ...loadedRoll, id: "newer", loaded_on: `${year}-09-05`, finished_on: `${year}-11-20` },
    { ...loadedRoll, id: "older", loaded_on: `${year}-09-10`, finished_on: `${year}-11-02` },
  ];
  const user = renderForm();
  await fillByHand(user);
  await choose(user, "Format", "35mm");
  expect(await screen.findByText(/on 10 September\.$/)).toBeInTheDocument();
});

it("a loaded roll chosen by mistake can be let go without losing the entry", async () => {
  const { user } = renderApp(<RollForm start={loadedRoll} />);
  await user.type(screen.getByLabelText("Subject"), "harbour");
  await choose(user, "Developer", "HC-110");
  await user.click(screen.getByRole("button", { name: "Log as a different roll" }));
  expect(stockBox()).toBeChecked();
  expect(screen.getByLabelText("Subject")).toHaveValue("harbour");
  await user.click(screen.getByRole("button", { name: "Log roll" }));
  await screen.findByText("Roll logged.");
  expect(posted()).toMatchObject({ loaded_roll_id: null, counts_against_stock: true });
});

it("a roll logged elsewhere shows the reason", async () => {
  const detail = "That roll is no longer loaded or waiting. It may already have been logged.";
  api.handler = (url, method) =>
    url === "/api/rolls" && method === "POST" ? reply({ detail }, 404) : undefined;
  const { user } = renderApp(<RollForm start={loadedRoll} />);
  await user.type(screen.getByLabelText("Subject"), "harbour");
  await choose(user, "Developer", "HC-110");
  await user.click(screen.getByRole("button", { name: "Log roll" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(detail);
  expect(screen.getByLabelText("Subject")).toHaveValue("harbour");
  expect(JSON.parse(localStorage.getItem("darkroom.draft")!).draft.loaded_roll_id).toBe("l1");
});

it("editing a logged roll never sends loaded_roll_id", async () => {
  api.loaded = [{ ...loadedRoll }];
  const roll = {
    ...loadedRoll, id: "r9", dev_date: `${year}-12-20`, lenses: [], developer: { id: "dev1", name: "HC-110" },
    dev_time_min: 9, filter: null, subject: null, year, month: 12, film_type: "bw", box_iso: 400,
  } as Roll;
  api.handler = (_url, method, body) => (method === "PATCH" ? reply({ ...roll, ...body }) : undefined);
  const { user } = renderApp(<RollForm roll={roll} />);
  await waitFor(() => expect(screen.getByLabelText("Film")).toHaveValue("film1"));
  expect(screen.queryByText(/This looks like/)).not.toBeInTheDocument();
  expect(stockBox()).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Save changes" }));
  await waitFor(() => expect(api.calls.some((c) => c.method === "PATCH")).toBe(true));
  expect(api.calls.find((c) => c.method === "PATCH")!.body).not.toHaveProperty("loaded_roll_id");
});

it("correcting the film while developing keeps the EI the roll was loaded at", async () => {
  const { user } = renderApp(<RollForm start={loadedRoll} />);
  await choose(user, "Film", "Portra 160");
  expect(screen.getByLabelText("EI")).toHaveValue("1600");
  expect(screen.getByText("(box ISO 160)")).toBeInTheDocument();
});

it("correcting the film of a roll loaded at box speed follows the new box speed", async () => {
  const { user } = renderApp(<RollForm start={{ ...loadedRoll, ei: 400 }} />);
  await choose(user, "Film", "Portra 160");
  expect(screen.getByLabelText("EI")).toHaveValue("160");
});

it("logging a different roll takes it from stock even if the loaded one was not", async () => {
  const { user } = renderApp(<RollForm start={{ ...loadedRoll, counts_against_stock: false }} />);
  await user.click(screen.getByRole("button", { name: "Log as a different roll" }));
  expect(stockBox()).toBeChecked();
});
