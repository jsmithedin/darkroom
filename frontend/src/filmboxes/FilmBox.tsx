import { useId } from "react";
import { DESIGNS, type Design, type PlainType, plainFront } from "./designs";

export interface BoxedFilm {
  name: string;
  type?: PlainType;
}

/** Names are typed by hand, so "HP5", "Ilford HP5+" and "hp5 plus" all find the same box. */
export function findDesign(name: string): Design | undefined {
  return DESIGNS.find((d) => d.match.test(name));
}

/** The film's own colour, or a neutral for a film with no drawing. */
export function filmAccent(name: string): string {
  return findDesign(name)?.accent ?? "#a9a9a6";
}

/** Medium format film comes in a long box, everything else in a short one. */
export function isLong(format?: string): boolean {
  return /^(120|220|620)\b/.test(format?.trim() ?? "");
}

/**
 * The front of a film's box. It is decoration: always put the film's name in real text beside it.
 * It fills the width of its container.
 */
export function FilmBox({ film, format }: { film: BoxedFilm; format?: string }) {
  const id = `box${useId().replace(/\W/g, "")}`;
  const long = isLong(format);
  const front = { w: long ? 156 : 104, id, name: film.name };
  const design = findDesign(film.name);
  return (
    <svg className={`film-box${long ? " long" : ""}`} viewBox={`0 0 ${front.w} 70`} aria-hidden="true">
      {design ? design.front(front) : plainFront(front, film.type ?? "bw")}
    </svg>
  );
}
