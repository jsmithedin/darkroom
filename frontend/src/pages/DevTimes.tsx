import { type FormEvent, useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import {
  type DevTimeGroup,
  useCreateDevTimeRef,
  useDeleteDevTimeRef,
  useDevTimes,
  useUpdateDevTimeRef,
} from "../api/devtimes";
import { ConfirmButton } from "../components/Confirm";
import { ErrorNote } from "../components/ErrorNote";
import { Loading } from "../components/Loading";
import { RefSelect } from "../components/RefSelect";
import { FilmBox } from "../filmboxes/FilmBox";
import { formatDay } from "../lib/format";

function RefForm({ onDone }: { onDone: () => void }) {
  const create = useCreateDevTimeRef();
  const [filmId, setFilmId] = useState("");
  const [developerId, setDeveloperId] = useState("");
  const [ei, setEi] = useState("");
  const [minutes, setMinutes] = useState("");
  const [notes, setNotes] = useState("");

  function submit(e: FormEvent) {
    e.preventDefault();
    create.mutate(
      {
        film_id: filmId,
        developer_id: developerId,
        ei: Number(ei),
        minutes: Number(minutes),
        notes: notes.trim() || null,
      },
      { onSuccess: onDone },
    );
  }

  return (
    <form onSubmit={submit} className="stack panel form-grid filter-panel" aria-label="Add reference time">
      <h2>Add a reference time</h2>
      <RefSelect kind="films" label="Film" value={filmId} onChange={setFilmId} required />
      <Label>
        EI
        <Input inputMode="decimal" value={ei} onChange={(e) => setEi(e.target.value)} required />
      </Label>
      <RefSelect
        kind="developers"
        label="Developer"
        value={developerId}
        onChange={setDeveloperId}
        required
      />
      <Label>
        Minutes
        <Input
          inputMode="decimal"
          value={minutes}
          onChange={(e) => setMinutes(e.target.value)}
          required
        />
      </Label>
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <ErrorNote error={create.error} />
      <div className="actions">
        <Button type="submit" size="lg" disabled={create.isPending}>
          Save reference
        </Button>
        <Button variant="secondary" onClick={onDone}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

function Reference({ group }: { group: DevTimeGroup }) {
  const update = useUpdateDevTimeRef();
  const remove = useDeleteDevTimeRef();
  const [editing, setEditing] = useState(false);
  const [minutes, setMinutes] = useState("");
  const ref = group.reference;
  if (!ref) return <p className="muted">No reference time.</p>;

  if (editing) {
    return (
      <form
        className="row"
        aria-label="Edit reference time"
        onSubmit={(e) => {
          e.preventDefault();
          update.mutate(
            { id: ref.id, minutes: Number(minutes) },
            { onSuccess: () => setEditing(false) },
          );
        }}
      >
        <Label>
          Minutes
          <Input
            inputMode="decimal"
            value={minutes}
            onChange={(e) => setMinutes(e.target.value)}
            required
          />
        </Label>
        <Button type="submit" variant="secondary">
          Save
        </Button>
        <Button variant="ghost" onClick={() => setEditing(false)}>
          Cancel
        </Button>
        <ErrorNote error={update.error} />
      </form>
    );
  }

  return (
    <div>
      <div className="row reference">
        <span>
          Reference: <strong>{ref.minutes} min</strong>
          {ref.notes ? ` (${ref.notes})` : ""}
        </span>
        <Button
          className="-ml-2.5"
          variant="ghost"
          onClick={() => {
            setMinutes(String(ref.minutes));
            setEditing(true);
          }}
        >
          Edit
        </Button>
        <ConfirmButton
          className="-ml-2.5"
          variant="ghost"
          title="Delete this reference time?"
          onConfirm={() => remove.mutate(ref.id)}
        >
          Delete
        </ConfirmButton>
      </div>
      <ErrorNote error={remove.error} />
    </div>
  );
}

export function DevTimes() {
  const [film, setFilm] = useState("");
  const [developer, setDeveloper] = useState("");
  const [ei, setEi] = useState("");
  const [adding, setAdding] = useState(false);
  const times = useDevTimes({ film, developer, ei: ei.trim() });

  return (
    <div className="wide">
      <header className="page-head">
        <h1>Dev times</h1>
        {!adding && (
          <div className="actions">
            <Button variant="secondary" onClick={() => setAdding(true)}>
              Add a reference time
            </Button>
          </div>
        )}
      </header>
      {adding && <RefForm onDone={() => setAdding(false)} />}

      <form className="row list-filters" aria-label="Filter dev times" onSubmit={(e) => e.preventDefault()}>
        <RefSelect kind="films" label="Film" value={film} onChange={setFilm} emptyLabel="Any" />
        <Label>
          EI
          <Input inputMode="decimal" value={ei} onChange={(e) => setEi(e.target.value)} />
        </Label>
        <RefSelect
          kind="developers"
          label="Developer"
          value={developer}
          onChange={setDeveloper}
          emptyLabel="Any"
        />
      </form>

      {times.isPending && <Loading boxed />}
      {times.isError && <Alert variant="destructive">Could not load dev times.</Alert>}
      {times.data?.length === 0 && <p>No dev times yet.</p>}
      <ul className="cards">
        {times.data?.map((g) => (
          <li key={`${g.film.id}:${g.ei}:${g.developer.id}`} className="boxed">
            <FilmBox film={g.film} />
            <section className="record" aria-label={`${g.film.name} at EI ${g.ei} in ${g.developer.name}`}>
              <h2>
                {g.film.name} at EI {g.ei}
              </h2>
              <p className="muted">{g.developer.name}</p>
              <Reference group={g} />
              {g.entries.length === 0 ? (
                <p className="small">No logged times.</p>
              ) : (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>Date</TableHead>
                      <TableHead>Minutes</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {g.entries.map((e) => (
                      <TableRow key={e.roll_id}>
                        <TableCell>{formatDay(e.dev_date)}</TableCell>
                        <TableCell>{e.minutes}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </section>
          </li>
        ))}
      </ul>
    </div>
  );
}
