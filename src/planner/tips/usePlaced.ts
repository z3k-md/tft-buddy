// Where an open tooltip goes in the planner. Its size is only known once it's drawn, so it's hidden
// until then.
import { nextTick, ref, watch, type CSSProperties, type Ref } from 'vue';
import { placeLabel, placeTip, type OpenTip } from '../../ui/tips';
import { clientRect, cssZoom } from '../../ui/zoom';

const HIDDEN: CSSProperties = { visibility: 'hidden' };

/** The style that places a tooltip's `box`. Call `place` when its size changes. */
export function usePlaced(box: Readonly<Ref<HTMLElement | null>>, open: () => OpenTip | null) {
  const style = ref(HIDDEN);

  async function place() {
    style.value = HIDDEN;
    await nextTick();
    const tip = open();
    const el = box.value;
    const planner = el?.offsetParent;
    if (!tip || !el || !planner) return;
    // The anchor is in client pixels, and the panel zooms the planner to the game's size.
    const zoom = cssZoom(planner);
    const from = clientRect(planner);
    const anchor = {
      left: (tip.rect.left - from.left) / zoom,
      right: (tip.rect.right - from.left) / zoom,
      top: (tip.rect.top - from.top) / zoom,
      bottom: (tip.rect.bottom - from.top) / zoom,
    };
    const room = { w: planner.clientWidth, h: planner.clientHeight };
    const { left, top } =
      tip.target.kind === 'label'
        ? placeLabel(anchor, el.offsetWidth, room)
        : placeTip(anchor, { w: el.offsetWidth, h: el.offsetHeight }, room);
    style.value = { left: `${left}px`, top: `${top}px` };
  }
  watch(open, place);

  return { style, place };
}
