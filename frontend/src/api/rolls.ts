import { keepPreviousData, useInfiniteQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { clearDraft } from "../lib/draft";
import { ApiError, apiFetch } from "./client";
import type { LoadedRoll } from "./loaded";
import type { FilmType } from "./reference";

export interface Ref {
  id: string;
  name: string;
}

export interface Roll {
  id: string;
  dev_date: string;
  camera: Ref;
  /** In the order used; the first is the main lens. Empty means N/A. */
  lenses: Ref[];
  format: Ref;
  film: Ref & { type: FilmType; box_iso: number };
  ei: number;
  developer: Ref;
  dev_time_min: number | null;
  filter: Ref | null;
  subject: string | null;
  notes: string | null;
  source: "factory" | "bulk";
  counts_against_stock: boolean;
  year: number;
  month: number;
  film_type: string;
  box_iso: number;
  stops_vs_box: string;
}

/** What the form edits: every value is a string so inputs stay controlled while typing. */
export interface RollDraft {
  dev_date: string;
  camera_id: string;
  /** One entry per lens picker; empty entries are ignored. */
  lens_ids: string[];
  format_id: string;
  film_id: string;
  ei: string;
  developer_id: string;
  dev_time_min: string;
  filter_id: string;
  subject: string;
  notes: string;
  source: "factory" | "bulk";
  counts_against_stock: boolean;
  /** The loaded roll being developed, or "". Only sent when creating. */
  loaded_roll_id: string;
}

export interface RollPage {
  items: Roll[];
  total: number;
  limit: number;
  offset: number;
}

/** The request body for create and update. */
export function draftToBody(d: RollDraft) {
  const orNull = (s: string) => (s.trim() === "" ? null : s.trim());
  return {
    dev_date: d.dev_date,
    camera_id: d.camera_id,
    lens_ids: [...new Set(d.lens_ids.filter(Boolean))],
    format_id: d.format_id,
    film_id: d.film_id,
    ei: Number(d.ei),
    developer_id: d.developer_id,
    dev_time_min: d.dev_time_min.trim() === "" ? null : Number(d.dev_time_min),
    filter_id: d.filter_id || null,
    subject: orNull(d.subject),
    notes: orNull(d.notes),
    source: d.source,
    counts_against_stock: d.counts_against_stock,
  };
}

export function rollToDraft(r: Roll): RollDraft {
  return {
    dev_date: r.dev_date,
    camera_id: r.camera.id,
    lens_ids: r.lenses.map((l) => l.id),
    format_id: r.format.id,
    film_id: r.film.id,
    ei: String(r.ei),
    developer_id: r.developer.id,
    dev_time_min: r.dev_time_min === null ? "" : String(r.dev_time_min),
    filter_id: r.filter?.id ?? "",
    subject: r.subject ?? "",
    notes: r.notes ?? "",
    source: r.source,
    counts_against_stock: r.counts_against_stock,
    loaded_roll_id: "",
  };
}

/** A new entry for a loaded roll: what was recorded at loading, laid over the usual setup. */
export function loadedToDraft(blank: RollDraft, r: LoadedRoll): RollDraft {
  return {
    ...blank,
    camera_id: r.camera.id,
    // the remembered lenses belong to the remembered camera
    lens_ids: blank.camera_id === r.camera.id ? blank.lens_ids : [],
    format_id: r.format.id,
    film_id: r.film.id,
    ei: String(r.ei),
    notes: r.notes ?? "",
    source: r.source,
    counts_against_stock: r.counts_against_stock,
    loaded_roll_id: r.id,
  };
}

const ROLL_PAGE = 20;

/** Matching rolls newest first, a page at a time, each page asked for by offset. */
export function useRollPages(filters: Record<string, string> = {}) {
  return useInfiniteQuery({
    queryKey: ["rolls", "pages", filters],
    queryFn: ({ pageParam }) => {
      const query = new URLSearchParams({
        ...filters,
        limit: String(ROLL_PAGE),
        offset: String(pageParam),
      });
      return apiFetch<RollPage>(`/api/rolls?${query}`);
    },
    initialPageParam: 0,
    getNextPageParam: (last) => {
      const next = last.offset + last.items.length;
      return last.items.length && next < last.total ? next : undefined;
    },
    placeholderData: keepPreviousData, // no flash while a filter is being typed
  });
}

/** The camera's most recent roll, or null when it has none yet. */
export async function fetchLastRoll(cameraId: string): Promise<Roll | null> {
  try {
    return await apiFetch<Roll>(`/api/cameras/${cameraId}/last-roll`);
  } catch (e) {
    if (e instanceof ApiError && e.status === 404) return null;
    throw e;
  }
}

function useInvalidateRolls() {
  const qc = useQueryClient();
  // logging, editing or deleting a roll changes the stock figures and past dev times too
  return () =>
    Promise.all(
      ["rolls", "stock", "dev-times"].map((key) => qc.invalidateQueries({ queryKey: [key] })),
    );
}

export function useCreateRoll() {
  const qc = useQueryClient();
  const invalidateRolls = useInvalidateRolls();
  const invalidateLoaded = () => qc.invalidateQueries({ queryKey: ["loaded"] });
  return useMutation({
    mutationFn: (d: RollDraft) =>
      apiFetch<Roll>("/api/rolls", {
        method: "POST",
        body: JSON.stringify({ ...draftToBody(d), loaded_roll_id: d.loaded_roll_id || null }),
      }),
    // Hook-level, so it runs even if the form has gone by the time the save returns.
    onSuccess: () => {
      clearDraft();
      return Promise.all([invalidateRolls(), invalidateLoaded()]);
    },
    // Refused, perhaps because the roll was logged elsewhere: show what is still loaded.
    onError: invalidateLoaded,
  });
}

export function useUpdateRoll(id: string) {
  const invalidate = useInvalidateRolls();
  return useMutation({
    mutationFn: (d: RollDraft) =>
      apiFetch<Roll>(`/api/rolls/${id}`, { method: "PATCH", body: JSON.stringify(draftToBody(d)) }),
    onSuccess: invalidate,
  });
}

export function useDeleteRoll() {
  const invalidate = useInvalidateRolls();
  return useMutation({
    mutationFn: (id: string) => apiFetch<void>(`/api/rolls/${id}`, { method: "DELETE" }),
    onSuccess: invalidate,
  });
}
