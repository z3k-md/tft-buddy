// The debug panel's list of the player's units: spot, champion and star.
import type { BoardUnit } from '../contract';

/** A champion's or a summon's name, by its id. */
export type NameOf = (id: string) => string;

/** On the bench, not the board. */
export const benched = ({ spot }: BoardUnit) => spot.startsWith('bench');

export interface UnitLine {
  /** "A4", or "b3" for the bench's third slot. */
  spot: string;
  /** "?" while it isn't known. */
  name: string;
  /** "2★", or "?" for a star not read. */
  star: string;
}

export function unitLines(units: BoardUnit[], nameOf: NameOf): UnitLine[] {
  return units.map((u) => ({
    spot: u.spot.replace('bench', 'b'),
    name: u.unit_id === null ? '?' : nameOf(u.unit_id),
    star: u.star === null ? '?' : `${u.star}★`,
  }));
}
