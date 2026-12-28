import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import {
  type LoadedRoll,
  useLoadCamera,
  useLoadedRolls,
  useRemoveLoaded,
  useUpdateLoaded,
} from "../api/loaded";
import { fetchLastRoll } from "../api/rolls";
import { stockCounts, useStock } from "../api/stock";
import { FilmBox } from "../filmboxes/FilmBox";
import { EI_PATTERN, keepChosenEi } from "../lib/ei";
import { ErrorNote } from "./ErrorNote";
import { RefSelect } from "./RefSelect";
import { todayLocal } from "./RollForm";

/** "Keep the Pan F in use too (it's in another back)", or all of them if several are in use. */
function keepLabel(current: LoadedRoll[]): string {
  const names = current.map((r) => r.film.name).join(" and ");
  return `Keep the ${names} in use too (${current.length > 1 ? "they're in other backs" : "it's in another back"})`;
}

/** Asks where the film went, since that decides whether it goes back into stock. */
function RemoveLoaded({ loaded, onCancel, onDone }: { loaded: LoadedRoll; onCancel: () => void; onDone: () => void }) {
  const remove = useRemoveLoaded();
  const go = (outcome: "restock" | "wasted") =>
    remove.mutate({ id: loaded.id, outcome }, { onSuccess: onDone });
  return (
    <div className="stack">
      <h2>Remove this roll?</h2>
      <p>
        {loaded.counts_against_stock
          ? `What happened to the ${loaded.film.name}?`
          : `The ${loaded.film.name} did not come from stock, so stock stays as it is.`}
      </p>
      <ErrorNote error={remove.error} />
      <div className="actions">
        {loaded.counts_against_stock ? (
          <>
            <button type="button" className="button" disabled={remove.isPending} onClick={() => go("restock")}>
              Put back in stock
            </button>
            <button type="button" className="button danger" disabled={remove.isPending} onClick={() => go("wasted")}>
              Wasted
            </button>
          </>
        ) : (
          <button type="button" className="button danger" disabled={remove.isPending} onClick={() => go("restock")}>
            Remove roll
          </button>
        )}
        <button type="button" className="button quiet" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}

interface Props {
  /** Present when changing a roll that is already loaded or waiting. */
  loaded?: LoadedRoll;
  onDone: () => void;
}

export function LoadForm({ loaded, onDone }: Props) {
  const qc = useQueryClient();
  const [camera, setCamera] = useState(loaded?.camera.id ?? "");
  const [film, setFilm] = useState(loaded?.film.id ?? "");
  const [format, setFormat] = useState(loaded?.format.id ?? "");
  const [ei, setEi] = useState(loaded ? String(loaded.ei) : "");
  const [boxIso, setBoxIso] = useState(loaded?.film.box_iso ?? null);
  const [loadedOn, setLoadedOn] = useState(loaded?.loaded_on ?? todayLocal());
  const [finishedOn, setFinishedOn] = useState(loaded?.finished_on ?? "");
  const [source, setSource] = useState(loaded?.source ?? "factory");
  const [notes, setNotes] = useState(loaded?.notes ?? "");
  const [fromStock, setFromStock] = useState(loaded?.counts_against_stock ?? true);
  const [keep, setKeep] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [localError, setLocalError] = useState("");

  const all = useLoadedRolls();
  const stock = useStock(false);
  const load = useLoadCamera();
  const update = useUpdateLoaded(loaded?.id ?? "");
  const mutation = loaded ? update : load;
  const current = loaded
    ? []
    : (all.data ?? []).filter((r) => r.camera.id === camera && r.finished_on === null);

  async function pickCamera(id: string) {
    setCamera(id);
    setKeep(false); // it was about the other camera's roll
    if (loaded || !id) return;
    const last = await qc.fetchQuery({
      queryKey: ["rolls", "last", id],
      queryFn: () => fetchLastRoll(id),
      staleTime: 0,
    });
    // only apply if the camera is still the chosen one when the answer arrives
    setCamera((now) => {
      if (now === id && last) setFormat(last.format.id);
      return now;
    });
  }

  /** `finished_on` is only sent for a roll waiting to be developed; null puts it back. */
  function save(finished: { finished_on?: string | null }) {
    setLocalError("");
    if (!EI_PATTERN.test(ei) || !(Number(ei) > 0)) {
      return setLocalError("EI must be a positive number, such as 400 or 12.5.");
    }
    const body = {
      camera_id: camera,
      film_id: film,
      format_id: format,
      ei: Number(ei),
      loaded_on: loadedOn,
      source,
      counts_against_stock: fromStock,
      notes: notes.trim() || null,
    };
    if (loaded) {
      update.mutate({ ...body, ...finished }, { onSuccess: onDone });
    } else {
      load.mutate({ ...body, keep_current: keep }, { onSuccess: onDone });
    }
  }

  function submit(e: FormEvent) {
    e.preventDefault();
    save(loaded?.finished_on ? { finished_on: finishedOn } : {});
  }

  if (loaded && removing) {
    return <RemoveLoaded loaded={loaded} onCancel={() => setRemoving(false)} onDone={onDone} />;
  }

  return (
    <form onSubmit={submit} className="stack" aria-label={loaded ? "Edit loaded roll" : "Load a camera"}>
      {loaded && <FilmBox film={loaded.film} format={loaded.format.name} />}
      <h2>{loaded ? "Edit loaded roll" : "Load a camera"}</h2>
      <RefSelect kind="cameras" label="Camera" value={camera} onChange={pickCamera} required />
      {current.length > 0 && (
        <label className="check">
          <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
          {keepLabel(current)}
        </label>
      )}
      <RefSelect
        kind="films"
        label="Film"
        value={film}
        onChange={(id, item) => {
          setFilm(id);
          if (!item?.box_iso) return;
          // EI starts at the box speed; a loaded roll already has one
          setEi(loaded ? keepChosenEi(ei, boxIso, item.box_iso) : String(item.box_iso));
          setBoxIso(item.box_iso);
        }}
        required
        counts={stockCounts(stock.data, format)}
      />
      <div className="row">
        <label>
          EI
          <input inputMode="decimal" value={ei} onChange={(e) => setEi(e.target.value)} placeholder="400 or 12.5" required />
        </label>
        <RefSelect kind="formats" label="Format" value={format} onChange={setFormat} required />
      </div>
      <div className="row">
        <label>
          Loaded on
          <input type="date" value={loadedOn} onChange={(e) => setLoadedOn(e.target.value)} required />
        </label>
        {loaded?.finished_on && (
          <label>
            Finished on
            <input type="date" value={finishedOn} onChange={(e) => setFinishedOn(e.target.value)} required />
          </label>
        )}
      </div>
      <label>
        Source
        <select value={source} onChange={(e) => setSource(e.target.value as LoadedRoll["source"])}>
          <option value="factory">Factory roll</option>
          <option value="bulk">Loaded from bulk</option>
        </select>
      </label>
      <label>
        Notes
        <textarea value={notes} onChange={(e) => setNotes(e.target.value)} rows={2} />
      </label>
      <label className="check">
        <input type="checkbox" checked={fromStock} onChange={(e) => setFromStock(e.target.checked)} />
        Take from stock
      </label>
      {!loaded && (
        <p className="small">
          Untick this only if your stock count already leaves this roll out, such as after a recount.
        </p>
      )}
      {localError && (
        <p role="alert" className="error">
          {localError}
        </p>
      )}
      <ErrorNote error={mutation.error} />
      <div className="actions">
        <button type="submit" className="button primary" disabled={mutation.isPending}>
          {loaded ? "Save changes" : "Load camera"}
        </button>
        {loaded?.finished_on && (
          <button
            type="button"
            className="button"
            disabled={update.isPending}
            onClick={() => save({ finished_on: null })}
          >
            Put back in the camera
          </button>
        )}
        {loaded && (
          <button type="button" className="button danger" onClick={() => setRemoving(true)}>
            Remove
          </button>
        )}
        <button type="button" className="button quiet" onClick={onDone}>
          Cancel
        </button>
      </div>
    </form>
  );
}
