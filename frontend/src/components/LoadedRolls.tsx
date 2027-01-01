import { useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { type LoadedRoll, useLoadedRolls, useUpdateLoaded } from "../api/loaded";
import { FilmBox } from "../filmboxes/FilmBox";
import { formatDay } from "../lib/format";
import { ErrorNote } from "./ErrorNote";
import { LoadForm } from "./LoadForm";
import { Loading } from "./Loading";
import { todayLocal } from "./RollForm";
import { Sheet } from "./Sheet";

type Develop = (roll: LoadedRoll) => void;

function LoadedCard({ roll, onEdit, onDevelop }: { roll: LoadedRoll; onEdit: () => void; onDevelop?: Develop }) {
  const update = useUpdateLoaded(roll.id);
  const day = roll.finished_on ?? roll.loaded_on;
  return (
    <li className="boxed">
      <FilmBox film={roll.film} format={roll.format.name} />
      <div className="record">
        <div className="record-head">
          <strong>{roll.camera.name}</strong>
          <Button variant="ghost" onClick={onEdit}>
            Edit
          </Button>
        </div>
        <p className="small">
          {roll.film.name}, {roll.format.name}, EI {roll.ei}
          {roll.stops_vs_box !== "0" && ` (${roll.stops_vs_box} stops)`}
        </p>
        <p className="small">
          {roll.finished_on ? "Finished" : "Loaded"} <time dateTime={day}>{formatDay(day)}</time>
          {!roll.counts_against_stock && ", not from stock"}
        </p>
        {roll.notes && <p className="small">{roll.notes}</p>}
        <div className="actions">
          {!roll.finished_on && (
            <Button
              variant="secondary"
              disabled={update.isPending}
              onClick={() => {
                // never before it was loaded, if that was entered with a later date
                const today = todayLocal();
                update.mutate({ finished_on: today > roll.loaded_on ? today : roll.loaded_on });
              }}
            >
              Finished
            </Button>
          )}
          {onDevelop && (
            <Button variant="secondary" onClick={() => onDevelop(roll)}>
              Develop
            </Button>
          )}
        </div>
        <ErrorNote error={update.error} />
      </div>
    </li>
  );
}

/** What is in the cameras now, and what has been shot and is waiting to be developed. */
export function LoadedRolls({ onDevelop }: { onDevelop?: Develop }) {
  const rolls = useLoadedRolls();
  // the roll being edited, or "new" while loading a camera
  const [open, setOpen] = useState<LoadedRoll | "new" | null>(null);
  const inCameras = rolls.data?.filter((r) => !r.finished_on) ?? [];
  const waiting = rolls.data?.filter((r) => r.finished_on) ?? [];

  const list = (label: string, items: LoadedRoll[]) => (
    <ul className="cards" aria-label={label}>
      {items.map((r) => (
        <LoadedCard key={r.id} roll={r} onEdit={() => setOpen(r)} onDevelop={onDevelop} />
      ))}
    </ul>
  );

  return (
    <div className="wide loaded">
      <section aria-label="In cameras">
        <div className="section-head">
          <h2>In cameras</h2>
          <Button variant="secondary" onClick={() => setOpen("new")}>
            Load a camera
          </Button>
        </div>
        {rolls.isPending && <Loading rows={1} boxed />}
        {rolls.isError && (
          <Alert variant="destructive">{rolls.error.message}</Alert>
        )}
        {rolls.data && inCameras.length === 0 && <p className="muted">No film loaded.</p>}
        {inCameras.length > 0 && list("In cameras", inCameras)}
      </section>
      {waiting.length > 0 && (
        <section aria-label="Waiting to be developed">
          <h2>Waiting to be developed</h2>
          {list("Waiting to be developed", waiting)}
        </section>
      )}
      {open && (
        <Sheet label={open === "new" ? "Load a camera" : "Edit loaded roll"} onClose={() => setOpen(null)}>
          <LoadForm loaded={open === "new" ? undefined : open} onDone={() => setOpen(null)} />
        </Sheet>
      )}
    </div>
  );
}
