import { screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, inject, it, vi } from "vitest";
import { Audit } from "../pages/Audit";
import { Dashboard } from "../pages/Dashboard";
import { DevTimes } from "../pages/DevTimes";
import { Inventory } from "../pages/Inventory";
import { LogRoll } from "../pages/LogRoll";
import { Purchases } from "../pages/Purchases";
import { Rolls } from "../pages/Rolls";
import { Stock } from "../pages/Stock";
import { LoadForm } from "../components/LoadForm";
import { Sheet } from "../components/Sheet";
import { installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import { comparison, period } from "../test/stats";

// jsdom has no canvas.
vi.mock("chart.js", () => {
  class Chart {
    static register() {}
    static defaults = { font: {} };
    update() {}
    destroy() {}
  }
  const part = {};
  return {
    Chart,
    BarController: part, BarElement: part, CategoryScale: part, Legend: part, LineController: part,
    LineElement: part, LinearScale: part, PointElement: part, Tooltip: part,
  };
});

// Vitest is configured with css: false, so use the stylesheet the build makes.
const css = inject("builtCss");

const film = { id: "f1", name: "Tri-X", type: "bw", box_iso: 400 };
const roll = {
  id: "r1", dev_date: "2026-01-01", camera: { id: "c1", name: "FM2" }, lenses: [], film,
  format: { id: "m35", name: "35mm" }, ei: 400, developer: { id: "d1", name: "HC-110" },
  dev_time_min: null, filter: null, subject: "Harbour", notes: null, source: "factory",
  counts_against_stock: true, stops_vs_box: "0",
};
const group = {
  film, ei: 400, developer: { id: "d1", name: "HC-110" },
  entries: [{ roll_id: "r1", dev_date: "2026-01-01", minutes: 6 }],
  reference: { id: "ref1", film, ei: 400, developer: { id: "d1", name: "HC-110" }, minutes: 6, notes: null },
};
const loaded = {
  id: "l1", camera: { id: "c1", name: "FM2" }, film, format: { id: "m35", name: "35mm" }, ei: 400,
  loaded_on: "2026-01-01", finished_on: null, source: "factory", counts_against_stock: true,
  notes: null, stops_vs_box: "0",
};
const event = {
  id: "e1", occurred_at: "2026-01-01T10:00:00Z", via: "token", client_id: null, actor: "laptop",
  tool: "log_roll", entity_type: "roll", entity_id: "r1", summary: {},
};

// jsdom does no layout, but it does cascade the real stylesheet, so declared sizes can be checked.
let style: HTMLStyleElement;
beforeEach(() => {
  style = document.createElement("style");
  style.textContent = css;
  document.head.append(style);
  installMockApi({
    loaded: [loaded, { ...loaded, id: "l2", finished_on: "2026-01-02" }],
    refs: {
      films: [{ id: "f1", name: "Tri-X", archived_at: null, type: "bw", box_iso: 400 }],
      formats: [{ id: "m35", name: "35mm", archived_at: null }],
      cameras: [{ id: "c1", name: "FM2", archived_at: null, fixed_lens: false }],
      lenses: [{ id: "l1", name: "50mm", archived_at: null }],
      developers: [{ id: "d1", name: "HC-110", archived_at: null }],
    },
    handler: (url) => {
      if (url.startsWith("/api/stock-movements")) {
        return reply({ items: [], total: 0, limit: 20, offset: 0 });
      }
      if (url.startsWith("/api/stock")) {
        return reply([{ film: { id: "f1", name: "Tri-X", type: "bw" }, format: { id: "m35", name: "35mm" }, rolls: 3 }]);
      }
      if (url.startsWith("/api/bulk-rolls") || url === "/api/stats/low-stock") return reply([]);
      if (url.startsWith("/api/rolls")) return reply({ items: [roll], total: 30, limit: 20, offset: 0 });
      if (url.startsWith("/api/dev-times")) return reply([group]);
      if (url.startsWith("/api/audit-events")) return reply({ items: [event], total: 120, limit: 50, offset: 0 });
      if (url.startsWith("/api/inventory")) {
        const gear = { mount: "Nikon F", notes: null, archived_at: null, status: "owned" };
        return reply({ cameras: [{ ...gear, id: "c1", name: "FM2" }], lenses: [{ ...gear, id: "l1", name: "50mm" }] });
      }
      if (url === "/api/stats/camera-idle" || url === "/api/stats/spend") return reply([]);
      if (url.startsWith("/api/stats/period")) return reply(period());
      if (url.startsWith("/api/stats/compare")) return reply(comparison());
      return undefined;
    },
  });
});
afterEach(() => {
  style.remove();
  vi.unstubAllGlobals();
});

const TARGETS = "button, a[href], input, select, textarea, summary";
const px = (value: string) => {
  if (value === "auto" || value === "") return 0; // no rule sets a size
  const n = Number.parseFloat(value);
  if (Number.isNaN(n)) throw new Error(`computed size "${value}" is not a number`);
  return n;
};

function controls(root: HTMLElement) {
  return [...root.querySelectorAll<HTMLElement>(TARGETS)].filter((el) => {
    if (el instanceof HTMLInputElement && (el.type === "hidden")) return false;
    // A link in the middle of a sentence stays the height of the sentence.
    if (el.matches("p a:not(.min-h-touch)")) return false;
    return true;
  });
}

/** A checkbox or radio is small, but its label row is the touch target. */
function target(el: HTMLElement): HTMLElement {
  if (el instanceof HTMLInputElement && ["checkbox", "radio"].includes(el.type)) {
    return el.closest("label") ?? el;
  }
  return el;
}

it("lets a Tailwind class win over global.css, and global.css over Tailwind's reset", () => {
  const heading = document.createElement("h2");
  document.body.append(heading);
  expect(getComputedStyle(heading).fontWeight).toBe("650");
  heading.className = "font-bold";
  expect(getComputedStyle(heading).fontWeight).toBe("700");
  heading.remove();
});

const screens = [
  ["log", <LogRoll key="log" />, "/"],
  ["loading a camera", <Sheet key="lc" label="Load a camera" onClose={() => {}}><LoadForm onDone={() => {}} /></Sheet>, "/"],
  ["purchases", <Purchases key="p" />, "/purchases"],
  ["stock", <Stock key="s" />, "/stock"],
  ["history", <Rolls key="r" />, "/rolls"],
  ["stats", <Dashboard key="d" />, "/dashboard"],
  ["stats, past years", <Dashboard key="dp" />, "/dashboard?tab=past"],
  ["dev times", <DevTimes key="t" />, "/dev-times"],
  ["inventory", <Inventory key="i" />, "/inventory"],
  ["activity", <Audit key="a" />, "/audit"],
] as const;

for (const [name, ui, route] of screens) {
  it(`all interactive elements on ${name} are at least 44px tall`, async () => {
    renderApp(ui, route);
    await screen.findAllByRole("heading");
    await new Promise((r) => setTimeout(r, 50)); // let the queries settle
    const small = controls(document.body)
      .filter((el) => px(getComputedStyle(target(el)).minHeight) < 44)
      .map((el) => `${el.tagName.toLowerCase()} "${(el.textContent || el.getAttribute("aria-label") || el.getAttribute("name") || "").trim().slice(0, 30)}"`);
    expect(small).toEqual([]);
  });

  it(`text inputs on ${name} compute to 16px so iOS does not zoom`, async () => {
    renderApp(ui, route);
    await screen.findAllByRole("heading");
    await new Promise((r) => setTimeout(r, 50));
    const fields = [...document.body.querySelectorAll<HTMLElement>("input, select, textarea")].filter(
      (el) => !(el instanceof HTMLInputElement && ["hidden", "checkbox", "radio"].includes(el.type)),
    );
    if (name !== "activity" && !name.startsWith("stats")) expect(fields.length).toBeGreaterThan(0);
    const wrong = fields
      .filter((el) => px(getComputedStyle(el).fontSize) < 16)
      .map((el) => el.getAttribute("name") || el.getAttribute("aria-label") || el.tagName);
    expect(wrong).toEqual([]);
  });
}
