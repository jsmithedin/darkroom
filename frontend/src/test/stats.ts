import { type MockApi, installMockApi, reply } from "./mockApi";

const film = (id: string, name: string, type = "bw") => ({ id, name, type });
const FORMATS = { m35: { id: "m35", name: "35mm" }, m120: { id: "m120", name: "120" } };

/** All in January: 23 rolls of 120 and the rest 35mm, 8 in colour. */
const points = (year: number, count: number) =>
  Array.from({ length: 12 }, (_, i) => ({
    year,
    month: i + 1,
    count: i === 0 ? count : 0,
    cumulative: count,
    formats: i === 0 ? [{ id: "m35", name: "35mm", count: count - 23 }, { id: "m120", name: "120", count: 23 }] : [],
    types: i === 0 ? [{ id: null, name: "bw", count: count - 8 }, { id: null, name: "colour", count: 8 }] : [],
  }));

export const period = (over: Record<string, unknown> = {}) => ({
  period: "year",
  start: "2026-01-01",
  end: "2026-12-28",
  total: 60,
  previous_total: 59,
  points: points(2026, 60),
  breakdowns: {
    film: [{ id: "f1", name: "Ilford HP5", count: 8 }, { id: "f2", name: "Fomapan 100", count: 4 }],
    camera: [{ id: "c1", name: "Contax RX", count: 8 }, { id: "c2", name: "Canon 7", count: 2 }],
    developer: [{ id: "d1", name: "Rodinal 1+50", count: 25 }],
    format: [{ id: "m35", name: "35mm", count: 37 }, { id: "m120", name: "120", count: 23 }],
    type: [{ id: null, name: "bw", count: 51 }],
    source: [{ id: null, name: "factory", count: 54 }, { id: null, name: "bulk", count: 6 }],
    lens: [{ id: "l1", name: "Planar 50mm", count: 7 }, { id: "l2", name: "Mandler 35mm", count: 5 }],
    exposure: [
      { id: null, name: "box", count: 47 }, { id: null, name: "pushed", count: 12 }, { id: null, name: "pulled", count: 1 },
    ],
  },
  off_box: [
    { film_id: "f1", name: "Ilford HP5", ei: 1600, stops: "+2", count: 6 },
    { film_id: "f1", name: "Ilford HP5", ei: 800, stops: "+1", count: 1 },
    { film_id: "f6", name: "Fomapan 400", ei: 200, stops: "-1", count: 1 },
  ],
  ...over,
});

export const last12 = {
  ...period(),
  period: "last12",
  start: "2025-12-29",
  total: 61,
  previous_total: 58,
  points: [
    {
      year: 2025, month: 12, count: 1, cumulative: 1,
      formats: [{ id: "m120", name: "120", count: 1 }], types: [{ id: null, name: "bw", count: 1 }],
    },
    ...points(2026, 60),
  ],
};

const low = (item: object, format: object, rolls_remaining: number, days_of_stock: number, on_bulk_spool = false) => ({
  film: item, format, rolls_remaining, rolls_developed: 8, window_days: 365, days_of_stock, on_bulk_spool,
});

/** What each stats address answers; a test replaces the entries it cares about. */
export const answers = (): Record<string, unknown> => ({
  "/api/stats/period?period=year": period(),
  "/api/stats/period?period=last12": last12,
  "/api/stats/compare?whole_years=false": comparison(),
  "/api/stats/compare?whole_years=true": comparison({ whole_years: true }),
  "/api/stats/low-stock": [
    low(film("f2", "Fomapan 100"), FORMATS.m35, 0, 0, true),
    low(film("f3", "Ilford Pan F"), FORMATS.m120, 1, 9),
    low(film("f1", "Ilford HP5"), FORMATS.m35, 1, 45),
  ],
  "/api/stock": [
    { film: film("f1", "Ilford HP5"), format: FORMATS.m35, rolls: 1 },
    { film: film("f4", "Ilford FP4"), format: FORMATS.m120, rolls: 5 },
    { film: film("f5", "Kodak Gold", "colour"), format: FORMATS.m120, rolls: 16 },
  ],
  "/api/stats/camera-idle": [
    { camera_id: "c3", name: "Holga", last_used: null },
    { camera_id: "c2", name: "Canon 7", last_used: "2025-01-02" },
  ],
  "/api/stats/lens-idle": [
    { lens_id: "l3", name: "Jupiter-8", last_used: null },
    { lens_id: "l2", name: "Mandler 35mm", last_used: "2026-01-02" },
  ],
  "/api/stats/stock-cover": [
    { type: "bw", rolls: 6, rolls_developed: 51, window_days: 365, days_of_stock: 637 },
    { type: "colour", rolls: 16, rolls_developed: 8, window_days: 365, days_of_stock: 2555 },
  ],
  "/api/stats/spend": [
    { year: 2025, purchases_pence: 5010, bulk_pence: 300, rolls: 2, cost_per_roll_pence: 2655 },
    { year: 2026, purchases_pence: 0, bulk_pence: 100, rolls: 0, cost_per_roll_pence: null },
  ],
});

/** An answer that is a number is sent as that error status. */
export function installStatsApi(over: Record<string, unknown> = {}): MockApi {
  const all = { ...answers(), ...over };
  return installMockApi({
    refs: { films: [{ id: "f1", name: "Ilford HP5", type: "bw", box_iso: 400, archived_at: null }] },
    handler: (url) => {
      if (!(url in all)) return undefined;
      const answer = all[url];
      return typeof answer === "number" ? reply({ detail: "down" }, answer) : reply(answer);
    },
  });
}

const summary = (year: number, end: string, rolls: number, films: number, cameras: number) => ({
  year, end, rolls, films, cameras,
  monthly: Array.from({ length: 12 }, (_, i) => ({ month: i + 1, count: i === 0 ? rolls : 0, cumulative: rolls })),
});

export const comparison = (over: Record<string, unknown> = {}) => ({
  whole_years: false,
  today: "2026-12-28",
  years: [
    summary(2026, "2026-12-28", 60, 22, 14),
    summary(2025, "2025-12-28", 59, 23, 17),
    summary(2024, "2024-12-28", 30, 9, 6),
  ],
  breakdowns: {
    film: [
      { id: "f1", name: "Ilford HP5", counts: [8, 1, 0], change: 7 },
      { id: "f6", name: "Fomapan 400", counts: [4, 4, 1], change: 0 },
      { id: "f7", name: "Kentmere 400", counts: [2, 8, 3], change: -6 },
    ],
    camera: [{ id: "c1", name: "Contax RX", counts: [11, 0, 0], change: 11 }],
    developer: [{ id: "d1", name: "Rodinal 1+50", counts: [25, 10, 4], change: 15 }],
    format: [{ id: "m35", name: "35mm", counts: [37, 30, 20], change: 7 }],
    type: [{ id: null, name: "bw", counts: [51, 48, 30], change: 3 }],
    source: [{ id: null, name: "bulk", counts: [6, 0, 0], change: 6 }],
    lens: [{ id: "l1", name: "Planar 50mm", counts: [7, 0, 0], change: 7 }],
    exposure: [{ id: null, name: "pushed", counts: [12, 9, 2], change: 3 }],
  },
  ...over,
});
