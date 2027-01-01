import { useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { type AuditEvent, useAuditEvents } from "../api/audit";
import { Loading } from "../components/Loading";

const PAGE = 50;

function source(event: AuditEvent): string {
  if (event.via === "oauth") return `Connector: ${event.actor ?? event.client_id ?? "unknown"}`;
  return `Token: ${event.actor ?? "deleted token"}`;
}

function describe(event: AuditEvent): string {
  const s = event.summary as Record<string, unknown>;
  const name = (v: unknown) => (v && typeof v === "object" ? (v as { name?: string }).name : v);
  const parts = [name(s.film), name(s.format), name(s.camera), s.label, s.name, s.dev_date, s.occurred_on]
    .filter((p) => typeof p === "string" && p)
    .join(", ");
  return parts || event.entity_type;
}

export function Audit() {
  const [offset, setOffset] = useState(0);
  const query = useAuditEvents(offset, PAGE);

  return (
    <section className="stack wide" aria-label="Activity">
      <h1>Activity</h1>
      <p className="muted">Changes made through the MCP connector or a token, newest first.</p>
      {query.isPending && <Loading rows={6} />}
      {query.isError && (
        <Alert variant="destructive">
          <p>Could not load activity.</p>
          <Button className="mt-2 justify-self-start" variant="secondary" onClick={() => query.refetch()}>
            Retry
          </Button>
        </Alert>
      )}
      {query.data && query.data.items.length === 0 && <p>Nothing has been changed this way yet.</p>}
      {query.data && query.data.items.length > 0 && (
        <>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>When</TableHead>
                <TableHead>Action</TableHead>
                <TableHead>Record</TableHead>
                <TableHead>Made by</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {query.data.items.map((event) => (
                <TableRow key={event.id}>
                  <TableCell>{new Date(event.occurred_at).toLocaleString()}</TableCell>
                  <TableCell>{event.tool}</TableCell>
                  <TableCell>{describe(event)}</TableCell>
                  <TableCell>{source(event)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          <div className="actions">
            <Button
              variant="secondary"
              disabled={offset === 0}
              onClick={() => setOffset(Math.max(0, offset - PAGE))}
            >
              Newer
            </Button>
            <Button
              variant="secondary"
              disabled={offset + PAGE >= query.data.total}
              onClick={() => setOffset(offset + PAGE)}
            >
              Older
            </Button>
          </div>
        </>
      )}
    </section>
  );
}
