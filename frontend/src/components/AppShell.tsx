import {
  Activity,
  BookOpen,
  Camera,
  ChartColumn,
  Ellipsis,
  List,
  LogOut,
  type LucideIcon,
  Package,
  Plus,
  Settings,
  ShoppingBag,
  Timer,
} from "lucide-react";
import { useEffect, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { ApiError } from "../api/client";
import { useLogout, useMe } from "../api/hooks";
import { Loading } from "./Loading";
import { Sheet } from "./Sheet";

interface Section {
  to: string;
  label: string;
  icon: LucideIcon;
}

const MAIN: Section[] = [
  { to: "/", label: "Log", icon: Plus },
  { to: "/rolls", label: "History", icon: List },
  { to: "/stock", label: "Stock", icon: Package },
  { to: "/dashboard", label: "Stats", icon: ChartColumn },
];

const REST: Section[] = [
  { to: "/purchases", label: "Purchases", icon: ShoppingBag },
  { to: "/dev-times", label: "Dev times", icon: Timer },
  { to: "/inventory", label: "Inventory", icon: Camera },
  { to: "/reference", label: "Reference", icon: BookOpen },
  { to: "/audit", label: "Activity", icon: Activity },
  { to: "/settings", label: "Settings", icon: Settings },
];

function SectionLink({ to, label, icon: Icon }: Section) {
  return (
    <NavLink to={to} end={to === "/"}>
      <Icon aria-hidden="true" />
      {label}
    </NavLink>
  );
}

/** What the bottom bar has no room for: at the foot of the rail, or in the sheet that More opens. */
function Rest({ onSignOut }: { onSignOut: () => void }) {
  return (
    <>
      {REST.map((s) => <SectionLink key={s.to} {...s} />)}
      <button type="button" onClick={onSignOut}>
        <LogOut aria-hidden="true" />
        Sign out
      </button>
    </>
  );
}

/** A side rail on wide screens and a bottom bar with More on small ones; global.css decides which. */
function MainNav({ onSignOut }: { onSignOut: () => void }) {
  const [open, setOpen] = useState(false);
  const { pathname } = useLocation();

  useEffect(() => setOpen(false), [pathname]);

  return (
    <>
      <nav className="nav" aria-label="Main">
        <strong className="brand">Darkroom</strong>
        <div className="nav-main">
          {MAIN.map((s) => <SectionLink key={s.to} {...s} />)}
          <button
            type="button"
            className={`nav-more${REST.some((s) => pathname.startsWith(s.to)) ? " active" : ""}`}
            aria-haspopup="dialog"
            aria-expanded={open}
            onClick={() => setOpen(true)}
          >
            <Ellipsis aria-hidden="true" />
            More
          </button>
        </div>
        <div className="nav-rest">
          <Rest onSignOut={onSignOut} />
        </div>
      </nav>
      {open && (
        <Sheet label="More" onClose={() => setOpen(false)}>
          {/* A click on the section you are already in does not change the path, so close here too. */}
          <nav className="nav-sheet" aria-label="More" onClick={() => setOpen(false)}>
            <Rest onSignOut={onSignOut} />
          </nav>
        </Sheet>
      )}
    </>
  );
}

export function AppShell() {
  const me = useMe();
  const logout = useLogout();

  // Once signed in, keep the page mounted: a failed refetch (no signal, a restart) must not
  // throw away what is being typed. A 401 redirects from apiFetch.
  if (!me.data) {
    if (me.isPending) return <main><Loading /></main>;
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
