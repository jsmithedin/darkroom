import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { apiFetch } from "./client";
import type { FilmType } from "./reference";
import type { Ref } from "./rolls";

/** A roll in a camera, or shot and waiting to be developed. It left stock when it was loaded. */
export interface LoadedRoll {
  id: string;
  camera: Ref;
  film: Ref & { type: FilmType; box_iso: number };
  format: Ref;
  ei: number;
  loaded_on: string;
  /** Null while it is still in the camera. */
  finished_on: string | null;
  source: "factory" | "bulk";
  counts_against_stock: boolean;
  notes: string | null;
  stops_vs_box: string;
}

export interface LoadedRollInput {
  camera_id: string;
  film_id: string;
  format_id: string;
  ei: number;
  loaded_on: string;
  source: "factory" | "bulk";
  counts_against_stock: boolean;
  notes: string | null;
}

export type RemoveOutcome = "restock" | "wasted";

export function useLoadedRolls(options: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: ["loaded"],
    queryFn: () => apiFetch<LoadedRoll[]>("/api/loaded-rolls"),
    ...options,
  });
}

function useInvalidateLoaded() {
  const qc = useQueryClient();
  // a loaded roll has left stock, and a wasted one is in the stock history
  return () =>
    Promise.all(
      ["loaded", "stock", "movements"].map((key) => qc.invalidateQueries({ queryKey: [key] })),
    );
}

export function useLoadCamera() {
  const invalidate = useInvalidateLoaded();
  return useMutation({
    mutationFn: (body: LoadedRollInput & { keep_current: boolean }) =>
      apiFetch<LoadedRoll>("/api/loaded-rolls", { method: "POST", body: JSON.stringify(body) }),
    onSuccess: invalidate,
  });
}

export function useUpdateLoaded(id: string) {
  const invalidate = useInvalidateLoaded();
  return useMutation({
    mutationFn: (body: Partial<LoadedRollInput> & { finished_on?: string | null }) =>
      apiFetch<LoadedRoll>(`/api/loaded-rolls/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
    onSuccess: invalidate,
  });
}

export function useRemoveLoaded() {
  const invalidate = useInvalidateLoaded();
  return useMutation({
    mutationFn: ({ id, outcome }: { id: string; outcome: RemoveOutcome }) =>
      apiFetch<void>(`/api/loaded-rolls/${id}?outcome=${outcome}`, { method: "DELETE" }),
    onSuccess: invalidate,
  });
}
