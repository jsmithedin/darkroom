import { NavLink, Outlet } from "react-router-dom";
import { ApiError } from "../api/client";
import { useLogout, useMe } from "../api/hooks";

export function AppShell() {
  const me = useMe();
  const logout = useLogout();

  // Once signed in, keep the page mounted: a failed refetch (no signal, a restart) must not
  // throw away what is being typed. A 401 redirects from apiFetch.
  if (!me.data) {
    if (me.isPending) return <main><p>Loading…</p></main>;
    if (me.error instanceof ApiError && me.error.status === 401) {
      return <main><p>Redirecting to sign in…</p></main>;
    }
    return (
      <main>
        <p role="alert">Could not reach Darkroom.</p>
        <button type="button" className="button" onClick={() => me.refetch()}>
          Try again
        </button>
      </main>
    );
  }

  return (
    <div className="shell">
      <header className="topbar">
        <strong className="brand">Darkroom</strong>
        <nav aria-label="Main">
          <NavLink to="/" end>Log</NavLink>
          <NavLink to="/rolls">History</NavLink>
          <NavLink to="/dashboard">Dashboard</NavLink>
          <NavLink to="/stock">Stock</NavLink>
          <NavLink to="/purchases">Purchases</NavLink>
          <NavLink to="/dev-times">Dev times</NavLink>
          <NavLink to="/inventory">Inventory</NavLink>
          <NavLink to="/reference">Reference</NavLink>
          <NavLink to="/audit">Activity</NavLink>
          <NavLink to="/settings">Settings</NavLink>
        </nav>
        <button type="button" className="link" onClick={() => logout.mutate()}>
          Sign out
        </button>
      </header>
      <main>
        <Outlet />
      </main>
    </div>
  );
}
