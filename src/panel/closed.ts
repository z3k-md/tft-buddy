// Whether the panel is closed, for what its page must stop then: hiding the window doesn't stop the
// page from drawing.
import type { PlannerBridge } from '../planner/contract/bridge';
import type { Keep } from '../lifecycle';

/**
 * Says whether the panel is closed, now and each time that changes. The panel can open before its
 * page is there to hear it (a new install's first start, a reload), so the window is asked too, once
 * the page listens; an event meanwhile knows better than the answer.
 */
export async function followClosed(
  bridge: Pick<PlannerBridge, 'onOpened' | 'onClosed'>,
  keep: Keep,
  visible: () => Promise<boolean>,
  say: (closed: boolean) => void
): Promise<void> {
  let told = false;
  const tell = (closed: boolean) => {
    told = true;
    say(closed);
  };
  await Promise.all([
    keep(bridge.onOpened(() => tell(false))),
    keep(bridge.onClosed(() => tell(true))),
  ]);
  const shown = await visible().catch(() => true);
  if (!told) say(!shown);
}
