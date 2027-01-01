import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { CheckField } from "@/components/CheckField";
import { apiFetch } from "../api/client";
import {
  type CreatedToken,
  type Scope,
  type Token,
  useConnections,
  useCreateToken,
  useRevokeConnection,
  useRevokeToken,
  useTokens,
} from "../api/hooks";
import { ConfirmButton } from "../components/Confirm";
import { Loading } from "../components/Loading";

const EXPIRY_OPTIONS = [
  { label: "30 days", days: 30 },
  { label: "90 days", days: 90 },
  { label: "1 year", days: 365 },
  { label: "Never", days: 0 },
];

function formatDate(iso: string | null): string {
  return iso ? new Date(iso).toLocaleDateString() : "never";
}

function status(t: Token): string {
  if (t.revoked_at) return "revoked";
  if (t.expires_at && new Date(t.expires_at) <= new Date()) return "expired";
  return "active";
}

function NewTokenForm({ onCreated }: { onCreated: (t: CreatedToken) => void }) {
  const create = useCreateToken();
  const [name, setName] = useState("");
  const [write, setWrite] = useState(false);
  const [days, setDays] = useState(90);

  function submit(e: FormEvent) {
    e.preventDefault();
    const scopes: Scope[] = write ? ["films:write"] : ["films:read"];
    const expires_at = days ? new Date(Date.now() + days * 86_400_000).toISOString() : null;
    create.mutate(
      { name: name.trim(), scopes, expires_at },
      {
        onSuccess: (t) => {
          setName("");
          onCreated(t);
        },
      },
    );
  }

  return (
    <form onSubmit={submit} className="stack form-grid">
      <Label>
        Name
        <Input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. Claude Code"
          required
          maxLength={100}
        />
      </Label>
      <CheckField checked={write} onChange={setWrite}>
        Allow changes (otherwise read-only)
      </CheckField>
      <Label>
        Expires
        <NativeSelect value={days} onChange={(e) => setDays(Number(e.target.value))}>
          {EXPIRY_OPTIONS.map((o) => (
            <NativeSelectOption key={o.label} value={o.days}>
              {o.label}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      </Label>
      <Button type="submit" size="lg" disabled={create.isPending || !name.trim()}>
        Create token
      </Button>
      {create.isError && <Alert variant="destructive">{create.error.message}</Alert>}
    </form>
  );
}

function RevealedToken({ token, onDismiss }: { token: CreatedToken; onDismiss: () => void }) {
  const [copied, setCopied] = useState(false);
  return (
    <section className="reveal" aria-label="New token">
      <p>
        <strong>Copy this token now.</strong> It will not be shown again.
      </p>
      <code className="secret">{token.token}</code>
      <div className="row">
        <Button
          variant="secondary"
          onClick={async () => {
            await navigator.clipboard?.writeText(token.token);
            setCopied(true);
          }}
        >
          {copied ? "Copied" : "Copy"}
        </Button>
        <Button variant="secondary" onClick={onDismiss}>
          I have saved it
        </Button>
      </div>
    </section>
  );
}

function TokenList() {
  const tokens = useTokens();
  const revoke = useRevokeToken();

  if (tokens.isPending) return <Loading />;
  if (tokens.isError) return <Alert variant="destructive">{tokens.error.message}</Alert>;
  if (tokens.data.length === 0) return <p>No tokens yet.</p>;

  return (
    <ul className="cards">
      {tokens.data.map((t) => (
        <li key={t.id} className={status(t) === "active" ? "" : "muted"}>
          <div className="row spread">
            <strong>{t.name}</strong>
            <Badge variant="secondary">{status(t)}</Badge>
          </div>
          <div>
            <code>{t.prefix}…</code>, {t.scopes.includes("films:write") ? "read and write" : "read only"}
          </div>
          <div className="small">
            Created {formatDate(t.created_at)}, Expires {formatDate(t.expires_at)}, Last used{" "}
            {formatDate(t.last_used_at)}
          </div>
          {status(t) === "active" && (
            <ConfirmButton
              variant="destructive"
              disabled={revoke.isPending}
              title={`Revoke "${t.name}"?`}
              detail="Anything using it will stop working."
              onConfirm={() => revoke.mutate(t.id)}
            >
              Revoke
            </ConfirmButton>
          )}
        </li>
      ))}
    </ul>
  );
}

function ConnectedApps() {
  const apps = useConnections();
  const revoke = useRevokeConnection();
  return (
    <section aria-labelledby="apps-heading">
      <h2 id="apps-heading">Connected apps</h2>
      <p>Apps you allowed to sign in, such as the Claude connector.</p>
      {apps.isPending && <Loading />}
      {(apps.error ?? revoke.error) && (
        <Alert variant="destructive">{(apps.error ?? revoke.error)!.message}</Alert>
      )}
      {apps.data?.length === 0 && <p>No apps are connected.</p>}
      <ul className="cards">
        {apps.data?.map((app) => (
          <li key={app.client_id}>
            <strong>{app.name}</strong>
            <div>{app.scopes.includes("films:write") ? "read and write" : "read only"}</div>
            <div className="small">
              Connected {formatDate(app.connected_at)}, Last refreshed{" "}
              {formatDate(app.last_refreshed_at)}, Expires {formatDate(app.expires_at)} unless used
            </div>
            <ConfirmButton
              variant="destructive"
              disabled={revoke.isPending}
              title={`Revoke "${app.name}"?`}
              detail="It will have to sign in again."
              onConfirm={() => revoke.mutate(app.client_id)}
            >
              Revoke
            </ConfirmButton>
          </li>
        ))}
      </ul>
    </section>
  );
}

function ExportSection() {
  const tables = useQuery({
    queryKey: ["export", "tables"],
    queryFn: () => apiFetch<string[]>("/api/export"),
  });
  return (
    <section aria-labelledby="export-heading">
      <h2 id="export-heading">Export</h2>
      <p>
        Download any table as a CSV file. It is your whole log in plain text, for spreadsheets or
        a backup you can read.
      </p>
      {tables.isPending && <Loading />}
      {tables.isError && (
        <Alert variant="destructive">{tables.error.message}</Alert>
      )}
      {tables.data && (
        <ul className="cards">
          {tables.data.map((table) => (
            <li key={table}>
              <a className={buttonVariants({ variant: "secondary" })} href={`/api/export/${table}.csv`} download>
                {table.replaceAll("_", " ")}.csv
              </a>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function Settings() {
  const [revealed, setRevealed] = useState<CreatedToken | null>(null);
  return (
    <>
      <section aria-labelledby="tokens-heading">
        <h2 id="tokens-heading">Access tokens</h2>
        <p>Tokens let scripts and AI clients use your data. Treat them like passwords.</p>
        {revealed && <RevealedToken token={revealed} onDismiss={() => setRevealed(null)} />}
        <NewTokenForm onCreated={setRevealed} />
        <TokenList />
      </section>
      <ConnectedApps />
      <ExportSection />
    </>
  );
}
