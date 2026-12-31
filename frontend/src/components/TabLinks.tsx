import { NavLink } from "react-router-dom";
import { buttonVariants } from "@/components/ui/button";

interface Props {
  label: string;
  links: { to: string; label: string }[];
}

/** Pages of one section, as a row that looks like `Tabs`. They are links because each has its own address. */
export function TabLinks({ label, links }: Props) {
  return (
    <nav className="mb-5.5 flex flex-wrap gap-1.5" aria-label={label}>
      {links.map((l) => (
        <NavLink
          key={l.to}
          to={l.to}
          end
          className={({ isActive }) =>
            buttonVariants({ variant: isActive ? "default" : "secondary", className: "font-semibold" })
          }
        >
          {l.label}
        </NavLink>
      ))}
    </nav>
  );
}
