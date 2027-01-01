// The debug panel's Collab line: a bar that starts empty with every group possible and fills as
// the shop rules groups out, full only once the game's group is known; then its champions and
// the round it became known. Shop reads that disagree with the group are named, in red.
import type { CollabStatus, Stage } from '../contract';
import type { NameOf } from './units';

/** "2-1". */
export const round = ({ stage, round }: Stage) => `${stage}-${round}`;

/** The last time the groups left changed. */
export interface Narrowing {
  /** Which were left, as their indices in order. */
  left: string;
  /** The round shown when it came; null before any is read. */
  round: string | null;
}

/** The last narrowing once `status` came: the same one while the same groups are left. As many as
 * before can be another (one sole group corrected to another), and a new game starts over. */
export function narrowed(
  last: Narrowing | null,
  { groups, left, seen, ruled_out }: CollabStatus,
  round: string | null
): Narrowing {
  const now = left.join();
  const fresh = left.length === groups.length && !seen.length && !ruled_out.length;
  if (fresh) return { left: now, round: null };
  return last?.left === now ? last : { left: now, round };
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
function against(status: CollabStatus, group: string[], nameOf: NameOf): string {
  const out = status.ruled_out.filter((u) => group.includes(u)).map((u) => `${nameOf(u)} without`);
  const stray = status.seen.filter((u) => !group.includes(u)).map((u) => `${nameOf(u)} with`);
  return [...out, ...stray].join(', ');
}

/** `last` is the narrowing that left the groups in `status`. */
export function view(
  status: CollabStatus | null,
  last: Narrowing | null,
  nameOf: NameOf
): CollabView {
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
  const picked = status.picked !== null;
  return {
    kind: 'known',
    units: group.map(nameOf),
    picked,
    at: !picked && status.left.length === 1 && last ? last.round : null,
    progress: 1,
    disagree: against(status, group, nameOf),
  };
}
