/** The pasted text holds a TFT team-planner code (docs/team-codes.md). */
export function looksLikeTeamCode(text: string): boolean {
  return /0[12](?:[0-9a-f]{2,3}){10}(?:TFTSet\d+(?:_\w+)*|None)/i.test(text.replace(/\s+/g, ''));
}
