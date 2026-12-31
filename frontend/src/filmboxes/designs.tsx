import type { CSSProperties, ReactNode } from "react";

/*
 * Box fronts, drawn to look like the films they stand for. Every box is 70 units tall; a 35mm box
 * is 104 wide and a 120 box 156, so each drawing takes the width it has to fill.
 *
 * To add a film: add an entry to DESIGNS. No logo files or product photos, because the repository
 * is public; set names in type instead.
 */
interface Front {
  /** 104 for a short box, 156 for a long one. */
  w: number;
  /** Unique per box on the page, for gradient ids. */
  id: string;
  name: string;
}

export interface Design {
  match: RegExp;
  /** The film's own colour, for bars and the edges of a pile. Must read on the dark page. */
  accent: string;
  front: (f: Front) => ReactNode;
}

const WHITE = "#f3f3f0";
const INK = "#141414";

interface TextProps {
  x: number;
  y: number;
  size: number;
  fill?: string;
  weight?: number;
  /** Archivo's width axis, 62 to 125. */
  stretch?: number;
  anchor?: "start" | "middle" | "end";
  italic?: boolean;
  outline?: { color: string; width: number };
  children: ReactNode;
}

function T({ x, y, size, fill = "#fff", weight = 700, stretch = 100, anchor, italic, outline, children }: TextProps) {
  const style: CSSProperties = { fontStretch: `${stretch}%` };
  if (italic) style.fontStyle = "italic";
  if (outline) style.paintOrder = "stroke";
  return (
    <text
      x={x}
      y={y}
      fontSize={size}
      fontWeight={weight}
      fill={fill}
      textAnchor={anchor}
      stroke={outline?.color}
      strokeWidth={outline?.width}
      strokeLinejoin="round"
      style={style}
    >
      {children}
    </text>
  );
}

function Fill({ x = 0, y = 0, w, h, color }: { x?: number; y?: number; w: number; h: number; color: string }) {
  return <rect x={x} y={y} width={w} height={h} fill={color} />;
}

const long = (w: number) => w > 120;

function ilford(name: string, color: string, below: string, belowColor = color): Design["front"] {
  return ({ w }) => (
    <>
      <Fill w={w} h={70} color={WHITE} />
      <T x={w / 2} y={18} size={13.5} fill="#111" weight={900} stretch={118} anchor="middle">ILFORD</T>
      <T x={w / 2} y={39} size={23} fill={color} weight={900} stretch={88} anchor="middle">{name}</T>
      {below === "PLUS" ? (
        <>
          <Fill x={w / 2 - 19} y={42} w={38} h={11} color="#111" />
          <T x={w / 2} y={50.8} size={9.5} weight={900} stretch={112} anchor="middle">PLUS</T>
        </>
      ) : (
        <T x={w / 2} y={53} size={14} fill={belowColor} weight={900} anchor="middle">{below}</T>
      )}
      <Fill y={58} w={w} h={12} color={INK} />
      <T x={w / 2} y={66.4} size={6} weight={600} anchor="middle">HARMAN technology</T>
    </>
  );
}

function kentmere(iso: string, from: string, to: string): Design["front"] {
  return ({ w, id }) => (
    <>
      <defs>
        <linearGradient id={id} x1="0" x2="1" y1="0" y2=".5">
          <stop offset=".1" stopColor={from} />
          <stop offset="1" stopColor={to} />
        </linearGradient>
      </defs>
      <Fill w={w} h={70} color={`url(#${id})`} />
      <T x={w / 2} y={13} size={7} stretch={115} anchor="middle">KENTMERE</T>
      <g transform={`translate(${w / 2 - 38} 21)`} fill="#fff">
        <path d="M0 0h6v26H0z" />
        <path d="M8 13 20 0h8L16 13l12 13h-8z" />
      </g>
      <T x={w / 2 - 4} y={31} size={13} weight={600} stretch={105}>PAN</T>
      <T x={w / 2 - 4} y={47} size={18} weight={500}>{iso}</T>
      <Fill y={59} w={w} h={11} color={WHITE} />
      <T x={w / 2} y={66.6} size={5.6} fill="#222" weight={600} anchor="middle">BLACK &amp; WHITE FILM</T>
    </>
  );
}

function fomapan(iso: string, word: string, color: string): Design["front"] {
  const blue = "#2b3590";
  const navy = "#1b1f4d";
  return ({ w }) => (
    <>
      <Fill w={w} h={70} color={blue} />
      <path d={`M${w * 0.52} 0H${w}V70H${w * 0.82}z`} fill="#b3b7c2" />
      <T x={8} y={17} size={9} weight={500}>profi line</T>
      <T x={w - 8} y={17} size={9.5} fill={color} weight={800} anchor="end" outline={{ color: blue, width: 2.2 }}>{word}</T>
      <T x={w / 2} y={42} size={long(w) ? 27 : 20} weight={800} stretch={long(w) ? 100 : 86} anchor="middle" outline={{ color: blue, width: 1.6 }}>
        FOMAPAN
      </T>
      <Fill x={5} y={51} w={w - 10} h={13} color={color} />
      <T x={9} y={61} size={9.5} fill={navy} weight={800}>{iso}</T>
      <T x={w - 9} y={60.2} size={long(w) ? 6.2 : 5.4} fill={navy} anchor="end">
        {long(w) ? "BLACK/WHITE NEGATIVE FILM" : "BLACK/WHITE FILM"}
      </T>
    </>
  );
}

const KODAK_RED = "#c4161c";

function KodakProfessional() {
  return (
    <T x={9} y={63.5} size={9.1} fill={KODAK_RED} weight={800}>
      Kodak <tspan fontWeight={450}>Professional</tspan>
    </T>
  );
}

function kodakPro(name: string, color: string, band = "#fbb415"): Design["front"] {
  const small = name.length > 11;
  return ({ w }) => (
    <>
      <Fill w={w} h={70} color={band} />
      <Fill y={7} w={w} h={44} color={color} />
      <T x={9} y={34} size={small ? 15.5 : name.length > 9 ? 17 : 19} weight={600} stretch={small ? 82 : 96}>{name}</T>
      <T x={9} y={43.5} size={5.2} weight={600}>NEGATIVE FILM</T>
      <KodakProfessional />
    </>
  );
}

const gold: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#fbb415" />
    <T x={9} y={19} size={13} fill="#d0121b" weight={800}>Kodak</T>
    <Fill y={27} w={w} h={43} color="#77207f" />
    <T x={9} y={54} size={24} weight={500}>Gold</T>
    <T x={w - 9} y={54} size={15} weight={500} anchor="end">200</T>
  </>
);

const triX: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#fbb92a" />
    <T x={9} y={14} size={7.5} fill="#1a1a1a">TRI-X 400 FILM</T>
    <T x={9} y={39} size={26} fill="#125a43" weight={850} stretch={92}>400TX</T>
    <T x={9} y={47.5} size={4.8} fill="#125a43">BLACK &amp; WHITE NEGATIVE FILM</T>
    <KodakProfessional />
  </>
);

function fujicolor(iso: string): Design["front"] {
  return ({ w }) => (
    <>
      <Fill w={w} h={70} color="#0d8a3c" />
      <Fill x={8} y={9} w={w * 0.62} h={15} color={WHITE} />
      <T x={12} y={20.4} size={10} fill="#111" weight={900}>FUJIFILM</T>
      <Fill x={8} y={24} w={w * 0.62} h={30} color="#8c1c5e" />
      <T x={14} y={47} size={22} italic>{iso}</T>
      <T x={w - 8} y={60} size={14} weight={600} anchor="end" italic>36</T>
    </>
  );
}

const provia: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#241f6b" />
    <Fill w={w} h={17} color="#0f8f55" />
    <T x={8} y={12} size={8.5} weight={800}>FUJICHROME</T>
    <T x={8} y={27} size={7.5} fill="#cfd0ee" weight={500} italic>Professional</T>
    <rect x={7} y={31} width={w - 14} height={17} fill="#17134a" stroke="#d9c25a" strokeWidth={0.9} />
    <T x={w / 2} y={44} size={long(w) ? 15 : 13} stretch={long(w) ? 105 : 88} anchor="middle">PROVIA 100F</T>
    <T x={8} y={61} size={5.4} fill="#cfd0ee" weight={600}>COLOR REVERSAL FILM</T>
    <Fill y={66} w={w} h={4} color="#0f8f55" />
  </>
);

const phoenix2: Design["front"] = ({ w }) => {
  const marks = long(w) ? [101, 110] : [78, 86];
  return (
    <>
      <Fill w={w} h={70} color="#1766b5" />
      <g fill="#0c2f66">
        <path d={`M0 0h${w * 0.5}C${w * 0.3} 8 ${w * 0.34} 18 ${w * 0.2} 22 ${w * 0.1} 25 ${w * 0.08} 14 0 20z`} />
        <path d={`M${w} 70H${w * 0.4}c${w * 0.2}-4 ${w * 0.2}-14 ${w * 0.36}-16C${w * 0.9} 52 ${w * 0.9} 42 ${w} 38z`} />
      </g>
      <path d={`M${w * 0.62} 0c4 10-6 12-2 20 8-2 12-10 22-10 8 0 12 6 ${w * 0.2} 2V0z`} fill="#38a3e0" />
      <T x={9} y={27} size={7.5} weight={900} stretch={115}>HARMAN</T>
      <T x={9} y={45} size={long(w) ? 23 : 18} stretch={long(w) ? 78 : 70}>PHOENIX</T>
      {marks.map((x) => <path key={x} d={`M${x} 28h5l-3 20h-3z`} fill="#fff" />)}
      <T x={9} y={56} size={6}>ISO 200 COLOUR FILM</T>
    </>
  );
};

function harman(name: string, color: string, about: string): Design["front"] {
  return ({ w }) => (
    <>
      <Fill w={w} h={70} color={color} />
      <T x={w / 2} y={20} size={9} weight={900} stretch={115} anchor="middle">HARMAN</T>
      <T x={w / 2} y={45} size={25} fill="none" stretch={92} anchor="middle" outline={{ color: "#fff", width: 0.9 }}>{name}</T>
      <T x={w / 2} y={57} size={6} anchor="middle">{about}</T>
    </>
  );
}

const rolleiInfrared: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color={INK} />
    <T x={9} y={30} size={22} weight={800} stretch={84}>Rollei</T>
    <T x={9} y={50} size={17} fill="#f268ab" weight={750} stretch={80}>INFRARED</T>
    <T x={9} y={61} size={5.4} fill="#cfcfcf" weight={600}>BLACK &amp; WHITE FILM</T>
  </>
);

const bwxx: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#8d9094" />
    {[0, 61].map((y) => (
      <g key={y}>
        <Fill y={y} w={w} h={9} color="#161616" />
        {Array.from({ length: Math.floor(w / 10) }, (_, i) => (
          <rect key={i} x={i * 10 + 3} y={y + 2.4} width={5} height={4.2} rx={1} fill="#e9e9e6" />
        ))}
      </g>
    ))}
    <T x={w / 2} y={27} size={13} weight={500} stretch={80} anchor="middle">CineStill</T>
    <T x={w / 2} y={54} size={27} stretch={90} anchor="middle">XX</T>
  </>
);

const candido: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#33438f" />
    <T x={9} y={25} size={17} weight={800} stretch={72}>CANDIDO.</T>
    <T x={9} y={33} size={5} weight={500}>colour negative film</T>
    <T x={w - 9} y={62} size={7} weight={600} anchor="end">800</T>
  </>
);

/** The LomoChrome boxes: a coloured header with the red tag, over a dark panel in the film's tint. */
function lomochrome(name: string, header: string, tint: string): Design["front"] {
  return ({ w, id }) => (
    <>
      <defs>
        <linearGradient id={id} x1="0" x2="1" y1="0" y2="1">
          <stop offset="0" stopColor="#1c2b33" />
          <stop offset="1" stopColor={tint} />
        </linearGradient>
      </defs>
      <Fill w={w} h={70} color={`url(#${id})`} />
      <Fill w={w} h={24} color={header} />
      <Fill x={8} y={7} w={43} h={10} color="#e2231a" />
      <T x={29.5} y={14.4} size={7} weight={800} stretch={88} anchor="middle">lomography</T>
      <T x={8} y={39} size={9} fill="#e8e8e8" weight={600} stretch={105}>LOMOCHROME</T>
      <T x={8} y={54} size={16} weight={850} stretch={long(w) ? 100 : 84}>{name}</T>
      <T x={8} y={63} size={5} fill="#e8e8e8" weight={600}>COLOR NEGATIVE FILM</T>
    </>
  );
}

const tiger: Design["front"] = ({ w }) => (
  <>
    <Fill w={w} h={70} color="#8a9a62" />
    <path d={`M${w} 6 ${w - 34} 14 ${w} 20zM${w} 27 ${w - 26} 34 ${w} 40zM${w} 47 ${w - 36} 55 ${w} 61z`} fill="#27301c" />
    <Fill x={8} y={8} w={43} h={10} color="#e2231a" />
    <T x={29.5} y={15.4} size={7} weight={800} stretch={88} anchor="middle">lomography</T>
    <T x={8} y={35} size={9} fill="#1d2414" weight={700}>COLOR</T>
    <T x={8} y={52} size={19} fill="#1d2414" weight={850} stretch={88}>TIGER</T>
    <T x={8} y={62} size={6.5} fill="#1d2414">110 / ISO 200</T>
  </>
);

/** Film Washi names its films by letter: "Film Washi F" is a big stencilled F. */
const washi: Design["front"] = ({ w, name }) => {
  const letter = name.match(/washi\s+["“]?([a-z])\b/i)?.[1].toUpperCase() ?? "W";
  return (
    <>
      <Fill w={w} h={70} color={INK} />
      <Fill x={9} y={6} w={w - 18} h={58} color={WHITE} />
      <T x={w / 2} y={43} size={36} fill="#111" weight={900} stretch={75} anchor="middle">{letter}</T>
      <T x={w / 2} y={52} size={7.5} fill="#111" weight={800} stretch={112} anchor="middle">FILM WASHI</T>
      <T x={w / 2} y={59.5} size={5.5} fill="#111" weight={600} anchor="middle">black &amp; white</T>
    </>
  );
};

export const DESIGNS: Design[] = [
  { match: /\bhp\s?5/i, accent: "#1fae49", front: ilford("HP5", "#149a3b", "PLUS") },
  { match: /\bfp\s?4/i, accent: "#2a95d8", front: ilford("FP4", "#1480c4", "PLUS") },
  { match: /\bpan\s?f\b/i, accent: "#f29a16", front: ilford("PANF", "#f29a16", "PLUS") },
  { match: /\bdelta\b.*\b3200\b/i, accent: "#8a72d2", front: ilford("DELTA", "#6e55b8", "3200") },
  { match: /\bdelta\b.*\b100\b/i, accent: "#1f95d1", front: ilford("DELTA", "#1f95d1", "100") },
  { match: /\bsfx\b/i, accent: "#a559ea", front: ilford("SFX", "#8326d2", "200", "#111") },

  { match: /\bkentmere\b.*\b100\b/i, accent: "#1f9ab4", front: kentmere("100", "#1d53a8", "#1fb9b0") },
  { match: /\bkentmere\b.*\b200\b/i, accent: "#a8b43a", front: kentmere("200", "#2c57a6", "#c8c51f") },
  { match: /\bkentmere\b.*\b400\b/i, accent: "#b445aa", front: kentmere("400", "#47289a", "#c62f8c") },

  { match: /\bfoma(pan)?\b.*\b100\b/i, accent: "#6673e0", front: fomapan("100", "classic", "#f1e31c") },
  { match: /\bfoma(pan)?\b.*\b200\b/i, accent: "#f2682c", front: fomapan("200", "creative", "#f2682c") },
  { match: /\bfoma(pan)?\b.*\b400\b/i, accent: "#a2da34", front: fomapan("400", "action", "#b2ee3a") },

  { match: /\bektar\b/i, accent: "#c2382a", front: kodakPro("Ektar 100", "#86180f") },
  { match: /\bportra\s?160\b/i, accent: "#756df5", front: kodakPro("Portra 160", "#4840c8") },
  // T-Max 100 and P3200 have boxes of their own.
  { match: /\bt-?max\b(?!.*\b(100|p?3200)\b)/i, accent: "#f58d22", front: kodakPro("400 TMAX", "#4b4751", "#f58d22") },
  { match: /\bpro\s?image\b/i, accent: "#fbb415", front: kodakPro("Pro Image 100", "#161616") },
  { match: /\bkodak\s+gold\b/i, accent: "#fbb415", front: gold },
  { match: /\btri-?x\b/i, accent: "#fbb92a", front: triX },

  { match: /\bprovia\b/i, accent: "#19a468", front: provia },
  { match: /\bfuji.*\b200\b/i, accent: "#17a34a", front: fujicolor("200") },
  { match: /\bfuji(film|color)?\b.*\bcolou?r\b|\bfujicolor\b/i, accent: "#17a34a", front: fujicolor("100") },

  { match: /\bphoenix\s?(ii|2)\b/i, accent: "#2f86dc", front: phoenix2 },
  { match: /\bharman\s+red\b/i, accent: "#df3a43", front: harman("RED", "#cf1f29", "ISO 125 REDSCALE FILM") },
  { match: /\bazure\b/i, accent: "#1aa39b", front: harman("AZURE", "#1aa39b", "ISO 125 CREATIVE FILM") },

  { match: /\brollei\b.*\binfrared\b/i, accent: "#f268ab", front: rolleiInfrared },
  { match: /\bcinestill?\b.*\bbw\s?xx\b/i, accent: "#b9bcc0", front: bwxx },
  { match: /\bcandido\s?800\b/i, accent: "#6c80e4", front: candido },
  { match: /\blomo.*\bpurple\b/i, accent: "#9a6fe0", front: lomochrome("PURPLE", "#5b46a8", "#a8367f") },
  { match: /\blomo.*\bturquoise\b/i, accent: "#25b5b5", front: lomochrome("TURQUOISE", "#128f95", "#d27a2c") },
  { match: /\blomo.*\btiger\b/i, accent: "#9fb06f", front: tiger },
  { match: /\bfilm\s+washi\b/i, accent: "#d8d8d4", front: washi },
];

const PLAIN = {
  bw: { paper: "#d9d9d6", ink: "#1c1c1c" },
  colour: { paper: "#e6d9c4", ink: "#2c2114" },
  slide: { paper: "#cfdde6", ink: "#13242f" },
};

export type PlainType = keyof typeof PLAIN;

const PLAIN_LINES = 3;

/** Break a name into the lines of a plain box; a name that will not fit ends in an ellipsis. */
export function wrapName(name: string, w: number): string[] {
  const room = Math.floor((w - 16) / 6.6);
  const lines: string[] = [];
  for (const word of name.trim().split(/\s+/)) {
    const last = lines.at(-1);
    if (last !== undefined && last.length + 1 + word.length <= room) lines[lines.length - 1] = `${last} ${word}`;
    else lines.push(word);
  }
  const shown = lines.slice(0, PLAIN_LINES).map((l) => (l.length > room ? `${l.slice(0, room - 1)}…` : l));
  if (lines.length > PLAIN_LINES && !shown[PLAIN_LINES - 1].endsWith("…")) shown[PLAIN_LINES - 1] += "…";
  return shown;
}

/** A film with no drawing yet: a plain labelled box, tinted by film type. */
export function plainFront({ w, name }: Front, type: PlainType): ReactNode {
  const { paper, ink } = PLAIN[type];
  return (
    <>
      <Fill w={w} h={70} color={paper} />
      <Fill w={w} h={6} color={ink} />
      {wrapName(name, w).map((line, i) => (
        <T key={i} x={9} y={25 + i * 14} size={12.5} fill={ink} weight={750} stretch={88}>{line}</T>
      ))}
    </>
  );
}
