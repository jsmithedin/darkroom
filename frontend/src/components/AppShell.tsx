import { useEffect, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { ApiError } from "../api/client";
import { useLogout, useMe } from "../api/hooks";
import { NavIcon, type NavIconName } from "./NavIcon";

interface Section {
  to: string;
  label: string;
  icon: NavIconName;
}

const MAIN: Section[] = [
  { to: "/", label: "Log", icon: "log" },
  { to: "/rolls", label: "History", icon: "history" },
  { to: "/stock", label: "Stock", icon: "stock" },
  { to: "/dashboard", label: "Stats", icon: "stats" },
];

const REST: Section[] = [
  { to: "/purchases", label: "Purchases", icon: "purchases" },
  { to: "/dev-times", label: "Dev times", icon: "devTimes" },
  { to: "/inventory", label: "Inventory", icon: "inventory" },
  { to: "/reference", label: "Reference", icon: "reference" },
  { to: "/audit", label: "Activity", icon: "activity" },
  { to: "/settings", label: "Settings", icon: "settings" },
];

function SectionLink({ to, label, icon }: Section) {
  return (
    <NavLink to={to} end={to === "/"}>
      <NavIcon name={icon} />
      {label}
    </NavLink>
  );
}

/**
 * One nav for every size: a side rail on wide screens, and on small ones a bottom bar whose More
 * button opens the remaining sections above it. global.css decides which.
 */
function MainNav({ onSignOut }: { onSignOut: () => void }) {
  const [open, setOpen] = useState(false);
  const { pathname } = useLocation();

  useEffect(() => setOpen(false), [pathname]);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <>
      {open && <div className="nav-scrim" onClick={() => setOpen(false)} />}
      <nav className="nav" aria-label="Main">
        <strong className="brand">Darkroom</strong>
        <div className="nav-main">
          {MAIN.map((s) => <SectionLink key={s.to} {...s} />)}
          <button
            type="button"
            className={`nav-more${REST.some((s) => pathname.startsWith(s.to)) ? " active" : ""}`}
            aria-expanded={open}
            aria-controls="nav-rest"
            onClick={() => setOpen(!open)}
          >
            <NavIcon name="more" />
            More
          </button>
        </div>
        {/* A click on the section you are already in does not change the path, so close here too. */}
        <div id="nav-rest" className={`nav-rest${open ? " open" : ""}`} onClick={() => setOpen(false)}>
          {REST.map((s) => <SectionLink key={s.to} {...s} />)}
          <button type="button" onClick={onSignOut}>
            <NavIcon name="signOut" />
            Sign out
          </button>
        </div>
      </nav>
    </>
  );
}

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
        <Button variant="secondary" onClick={() => me.refetch()}>
          Try again
        </Button>
      </main>
    );
  }

  return (
    <div className="shell">
      <MainNav onSignOut={() => logout.mutate()} />
      <main>
        <Outlet />
      </main>
    </div>
  );
}
