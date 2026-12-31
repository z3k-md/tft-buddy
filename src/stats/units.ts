// The stats window's list of the player's units: spot, champion and star.
import type { BoardUnit } from '../contract';

/** A unit's name out of its id, for a window that reads no catalog: "Miss Fortune" for
 * "DA_MissFortune19", "Akali KDA" for "DA_AkaliKDA19", and a summon's, "Infernal Idol" for
 * "TFT19_Demonvision_InfernalIdol". */
export function championName(unitId: string): string {
  return unitId
    .replace(/^(DA_|TFT\d+_(\w+_)?)/, '')
    .replace(/_?\d+_?/g, ' ')
    .replace(/_/g, ' ')
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .trim();
}

export interface UnitLine {
  /** "A4", or "b3" for the bench's third slot. */
  spot: string;
  /** "?" while it isn't known. */
  name: string;
  /** "2★", or "?" for a star not read. */
  star: string;
}

export function unitLines(units: BoardUnit[]): UnitLine[] {
  return units.map((u) => ({
    spot: u.spot.replace('bench', 'b'),
    name: u.unit_id === null ? '?' : championName(u.unit_id),
    star: u.star === null ? '?' : `${u.star}★`,
  }));
}
