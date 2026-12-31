// The names players type: a champion's short ones, a name's words and its initials. And whether
// what's typed is a team code.
import { nameKey } from '../catalog';

/** Short names players type, folded, to the unit name each means. Only names in the catalog apply. */
const NICKNAMES: Readonly<Record<string, string>> = {
  tf: 'Twisted Fate',
  mf: 'Miss Fortune',
  asol: 'Aurelion Sol',
  ww: 'Warwick',
  j4: 'Jarvan IV',
  lb: 'LeBlanc',
  gp: 'Gangplank',
  tk: 'Tahm Kench',
  ks: "K'Sante",
  kda: 'K/DA Akali',
  td: 'True Damage Akali',
  tda: 'True Damage Akali',
  kat: 'Katarina',
  mundo: 'Dr. Mundo',
  nunu: 'Nunu & Willump',
  willump: 'Nunu & Willump',
  renata: 'Renata Glasc',
  kai: "Kai'Sa",
  kaisa: "Kai'Sa",
  lee: 'Lee Sin',
  wu: 'Wukong',
  vlad: 'Vladimir',
  morde: 'Mordekaiser',
  sera: 'Seraphine',
  baron: 'Baron Nashor',
  nash: 'Baron Nashor',
  yi: 'Master Yi',
  xin: 'Xin Zhao',
  cho: "Cho'Gath",
  kog: "Kog'Maw",
  vel: "Vel'Koz",
};

const nicksByName = new Map<string, string[]>();
for (const [nick, name] of Object.entries(NICKNAMES))
  nicksByName.set(name, [...(nicksByName.get(name) ?? []), nick]);

/** The short names players type for a unit, folded. */
export const nicknames = (unitName: string): readonly string[] => nicksByName.get(unitName) ?? [];

/** A name's words, folded. */
export const words = (s: string) =>
  s
    .split(/[\s\-/&]+/)
    .map(nameKey)
    .filter(Boolean);

/** "Ionic Spark" → "is", "Infernal Idol" → "ii". */
export function initials(words: string[]): string {
  return words.map((w) => w[0]).join('');
}

/** The pasted text holds a TFT team-planner code (docs/team-codes.md). */
export function looksLikeTeamCode(text: string): boolean {
  return /0[12](?:[0-9a-f]{2,3}){10}(?:TFTSet\d+(?:_\w+)*|None)/i.test(text.replace(/\s+/g, ''));
}
