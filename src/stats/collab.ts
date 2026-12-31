// The stats window's Collab line: a bar that starts empty with every group possible and fills as
// the shop rules groups out, full only once the game's group is known; then its champions and
// the round it became known. Shop reads that disagree with the group are named, in red. (The
// window is click-through, so nothing can wait in a tooltip; the dev log has each change.)
import type { CollabStatus, Stage } from '../contract';
import { championName } from './units';

/** "2-1". */
export const round = ({ stage, round }: Stage) => `${stage}-${round}`;

/** One narrowing: which groups were left (their indices, in order), how many, and the round shown
 * when it came (null before any is read). */
export interface Step {
  groups: string;
  left: number;
  round: string | null;
}

/** The trail with this status added: a new game (every group left, no evidence) starts it over,
 * and a status that leaves the same groups as the last step adds nothing. Another set of groups
 * is a new step even when it is as many (one sole group corrected to another). */
export function track(trail: Step[], status: CollabStatus, round: string | null): Step[] {
  const fresh =
    status.left.length === status.groups.length && !status.seen.length && !status.ruled_out.length;
  const step = { groups: status.left.join(','), left: status.left.length };
  if (fresh || !trail.length) return [{ ...step, round: fresh ? null : round }];
  if (trail[trail.length - 1].groups === step.groups) return trail;
  return [...trail, { ...step, round }];
}

export type CollabView =
  | { kind: 'none' }
  | {
      kind: 'open';
      left: number;
      total: number;
      /** The bar: 0 with every group possible, short of 1 until the group is known. */
      progress: number;
      /** How much the shop's reads weigh against every group left, or ''. */
      disagree: string;
    }
  | {
      kind: 'known';
      units: string[];
      picked: boolean;
      /** The round it became known, when read. */
      at: string | null;
      progress: 1;
      /** The champions the shop showed against the group, or ''. */
      disagree: string;
    };

/** Who the shop showed against a group: its champions without Collab, others with it. */
function against(status: CollabStatus, group: string[]): string {
  const out = status.ruled_out
    .filter((u) => group.includes(u))
    .map((u) => `${championName(u)} without`);
  const stray = status.seen.filter((u) => !group.includes(u)).map((u) => `${championName(u)} with`);
  return [...out, ...stray].join(', ');
}

export function view(status: CollabStatus | null, trail: Step[]): CollabView {
  if (!status) return { kind: 'none' };
  const total = status.groups.length;
  if (status.group === null) {
    const left = status.left.length;
    const progress = total ? (total - left) / total : 0;
    // `against` is a weight (a read with Collab outweighs one without), not a count of reads.
    const disagree = status.against ? `reads weigh ${status.against} against every group` : '';
    return { kind: 'open', left, total, progress, disagree };
  }
  const group = status.groups[status.group];
  const last = trail[trail.length - 1];
  const picked = status.picked !== null;
  return {
    kind: 'known',
    units: group.map(championName),
    picked,
    at: !picked && last?.left === 1 ? last.round : null,
    progress: 1,
    disagree: against(status, group),
  };
}
