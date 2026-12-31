const PATHS = {
  log: "M12 5v14M5 12h14",
  history: "M4 6h16M4 12h16M4 18h10",
  stock: "M3 8h18v11H3zM3 8l3-4h12l3 4M12 4v4",
  stats: "M5 20v-7M12 20V5M19 20v-10",
  purchases: "M5 8h14l-1 12H6zM9 8a3 3 0 0 1 6 0",
  devTimes: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18",
  inventory: "M3 8h4l2-3h6l2 3h4v11H3zM12 10a3 3 0 1 0 0 6 3 3 0 0 0 0-6",
  reference: "M5 4h14v16H5zM9 4v16",
  activity: "M3 12h4l3-7 4 14 3-7h4",
  settings: "M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4",
  signOut: "M14 4h5v16h-5M10 8l-4 4 4 4M6 12h9",
  more: "M5 12h.01M12 12h.01M19 12h.01",
};

export type NavIconName = keyof typeof PATHS;

export function NavIcon({ name }: { name: NavIconName }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={name === "more" ? 3.4 : 1.9}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
