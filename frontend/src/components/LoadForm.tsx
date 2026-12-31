import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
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
import { CheckField } from "./CheckField";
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
            <Button variant="secondary" disabled={remove.isPending} onClick={() => go("restock")}>
              Put back in stock
            </Button>
            <Button variant="destructive" disabled={remove.isPending} onClick={() => go("wasted")}>
              Wasted
            </Button>
          </>
        ) : (
          <Button variant="destructive" disabled={remove.isPending} onClick={() => go("restock")}>
            Remove roll
          </Button>
        )}
        <Button variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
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
        <CheckField checked={keep} onChange={setKeep}>
          {keepLabel(current)}
        </CheckField>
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
        <Label>
          EI
          <Input inputMode="decimal" value={ei} onChange={(e) => setEi(e.target.value)} placeholder="400 or 12.5" required />
        </Label>
        <RefSelect kind="formats" label="Format" value={format} onChange={setFormat} required />
      </div>
      <div className="row">
        <Label>
          Loaded on
          <Input type="date" value={loadedOn} onChange={(e) => setLoadedOn(e.target.value)} required />
        </Label>
        {loaded?.finished_on && (
          <Label>
            Finished on
            <Input type="date" value={finishedOn} onChange={(e) => setFinishedOn(e.target.value)} required />
          </Label>
        )}
      </div>
      <Label>
        Source
        <NativeSelect value={source} onChange={(e) => setSource(e.target.value as LoadedRoll["source"])}>
          <NativeSelectOption value="factory">Factory roll</NativeSelectOption>
          <NativeSelectOption value="bulk">Loaded from bulk</NativeSelectOption>
        </NativeSelect>
      </Label>
      <Label>
        Notes
        <Textarea value={notes} onChange={(e) => setNotes(e.target.value)} rows={2} />
      </Label>
      <CheckField checked={fromStock} onChange={setFromStock}>
        Take from stock
      </CheckField>
      {!loaded && (
        <p className="small">
          Untick this only if your stock count already leaves this roll out, such as after a recount.
        </p>
      )}
      {localError && (
        <Alert variant="destructive">{localError}</Alert>
      )}
      <ErrorNote error={mutation.error} />
      <div className="actions">
        <Button type="submit" size="lg" disabled={mutation.isPending}>
          {loaded ? "Save changes" : "Load camera"}
        </Button>
        {loaded?.finished_on && (
          <Button
            variant="secondary"
            disabled={update.isPending}
            onClick={() => save({ finished_on: null })}
          >
            Put back in the camera
          </Button>
        )}
        {loaded && (
          <Button variant="destructive" onClick={() => setRemoving(true)}>
            Remove
          </Button>
        )}
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
