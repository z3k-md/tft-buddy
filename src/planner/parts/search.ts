// The names players type: a champion's short ones, a name's words and its initials. And whether
// what's typed is a team code.
import { nameKey } from '../catalog';

/** The short names players type for a unit, folded, by its name in the catalog. */
const NICKNAMES: Readonly<Record<string, readonly string[]>> = {
  'Twisted Fate': ['tf'],
  'Miss Fortune': ['mf'],
  'Aurelion Sol': ['asol'],
  Warwick: ['ww'],
  'Jarvan IV': ['j4'],
  LeBlanc: ['lb'],
  Gangplank: ['gp'],
  'Tahm Kench': ['tk'],
  "K'Sante": ['ks'],
  'K/DA Akali': ['kda'],
  'True Damage Akali': ['td', 'tda'],
  Katarina: ['kat'],
  'Dr. Mundo': ['mundo'],
  'Nunu & Willump': ['nunu', 'willump'],
  'Renata Glasc': ['renata'],
  "Kai'Sa": ['kai', 'kaisa'],
  'Lee Sin': ['lee'],
  Wukong: ['wu'],
  Vladimir: ['vlad'],
  Mordekaiser: ['morde'],
  Seraphine: ['sera'],
  'Baron Nashor': ['baron', 'nash'],
  'Master Yi': ['yi'],
  'Xin Zhao': ['xin'],
  "Cho'Gath": ['cho'],
  "Kog'Maw": ['kog'],
  "Vel'Koz": ['vel'],
};

export const nicknames = (unitName: string): readonly string[] => NICKNAMES[unitName] ?? [];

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
