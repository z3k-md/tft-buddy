// `bun test`. Dragging a champion from the roster: when a press becomes a drag, which pointer
// counts, what a release drops, and the portrait under the pointer.
import { beforeEach, describe, expect, test } from 'bun:test';
import type { RosterAim } from './board';
import { DRAG_THRESHOLD, rosterDrag } from './rosterDrag';

const at = (clientX: number, clientY: number, pointerId = 1) => ({ pointerId, clientX, clientY });
const aimAt = (verdict: RosterAim['verdict'], bumps: number[] = []): RosterAim => ({
  hex: verdict === 'none' ? null : { row: 2, col: 3 },
  verdict,
  bumps,
});

/** A press on Jinx at (100, 100) that has moved onto the board. */
function dragging(zoom = 1) {
  rosterDrag.begin('DA_Jinx19', at(100, 100), zoom);
  rosterDrag.move(at(160, 120));
}

beforeEach(() => rosterDrag.cancel());

describe('rosterDrag', () => {
  test('a press becomes a drag at 4 client pixels, whatever the zoom', () => {
    expect(DRAG_THRESHOLD).toBe(4);
    rosterDrag.begin('DA_Jinx19', at(100, 100), 2);
    rosterDrag.move(at(103, 100));
    expect(rosterDrag.state.value).toEqual({
      unitId: 'DA_Jinx19',
      x: 100,
      y: 100,
      zoom: 2,
      moved: false,
    });
    rosterDrag.move(at(104, 100));
    expect(rosterDrag.state.value).toMatchObject({ x: 104, y: 100, moved: true });
    // Past the threshold every move counts, however small.
    rosterDrag.move(at(105, 101));
    expect(rosterDrag.state.value).toMatchObject({ x: 105, y: 101, moved: true });
  });

  test("another pointer's moves are ignored", () => {
    rosterDrag.begin('DA_Jinx19', at(100, 100), 1);
    rosterDrag.move(at(200, 200, 2));
    expect(rosterDrag.state.value).toMatchObject({ x: 100, y: 100, moved: false });
  });

  test("a release that didn't move isn't a drag: the click adds the champion", () => {
    rosterDrag.begin('DA_Jinx19', at(100, 100), 1);
    rosterDrag.move(at(102, 101));
    expect(rosterDrag.finish(at(102, 101))).toEqual({ dragged: false, drop: null });
    expect(rosterDrag.state.value).toBeNull();
  });

  test('a release over free hexes or units drops there', () => {
    for (const aim of [aimAt('place'), aimAt('bump', [0, 1])]) {
      dragging();
      rosterDrag.aim(aim);
      expect(rosterDrag.finish(at(160, 120))).toEqual({
        dragged: true,
        drop: { unitId: 'DA_Jinx19', hex: { row: 2, col: 3 } },
      });
      expect(rosterDrag.state.value).toBeNull();
    }
  });

  test('a release off the board drops nothing', () => {
    for (const aim of [aimAt('none'), null]) {
      dragging();
      if (aim) rosterDrag.aim(aim);
      expect(rosterDrag.finish(at(160, 120))).toEqual({ dragged: true, drop: null });
    }
  });

  test("another pointer's release leaves the drag going", () => {
    dragging();
    rosterDrag.aim(aimAt('place'));
    expect(rosterDrag.finish(at(160, 120, 2))).toEqual({ dragged: false, drop: null });
    expect(rosterDrag.state.value).toMatchObject({ unitId: 'DA_Jinx19', moved: true });
    expect(rosterDrag.target.value.verdict).toBe('place');
  });

  test('a cancelled drag is gone and drops nothing', () => {
    dragging();
    rosterDrag.aim(aimAt('place'));
    rosterDrag.cancel();
    expect(rosterDrag.state.value).toBeNull();
    expect(rosterDrag.ghost.value).toBeNull();
    expect(rosterDrag.finish(at(160, 120))).toEqual({ dragged: false, drop: null });
  });

  test("the board can't aim a press that hasn't moved yet", () => {
    rosterDrag.begin('DA_Jinx19', at(100, 100), 1);
    rosterDrag.aim(aimAt('place'));
    expect(rosterDrag.target.value.verdict).toBe('none');
    rosterDrag.move(at(160, 120));
    expect(rosterDrag.finish(at(160, 120))).toEqual({ dragged: true, drop: null });
  });

  test('the same aim again changes nothing; another hex, verdict or bump does', () => {
    dragging();
    rosterDrag.aim(aimAt('bump', [1]));
    const first = rosterDrag.target.value;
    rosterDrag.aim(aimAt('bump', [1]));
    expect(rosterDrag.target.value).toBe(first);
    for (const next of [
      aimAt('bump', [2]),
      aimAt('place'),
      { ...aimAt('place'), hex: { row: 0, col: 0 } },
      aimAt('none'),
    ]) {
      rosterDrag.aim(next);
      expect(rosterDrag.target.value).toBe(next);
    }
  });

  test("a new press forgets the last drag's aim", () => {
    dragging();
    rosterDrag.aim(aimAt('place'));
    rosterDrag.finish(at(160, 120, 2));
    rosterDrag.begin('DA_Lux19', at(100, 100), 1);
    expect(rosterDrag.target.value).toEqual({ hex: null, verdict: 'none', bumps: [] });
    rosterDrag.move(at(160, 120));
    expect(rosterDrag.finish(at(160, 120))).toEqual({ dragged: true, drop: null });
  });

  test('the portrait follows the pointer in page pixels', () => {
    rosterDrag.begin('DA_Jinx19', at(100, 100), 1.25);
    expect(rosterDrag.ghost.value).toBeNull();
    rosterDrag.move(at(250, 125));
    expect(rosterDrag.ghost.value).toEqual({
      unitId: 'DA_Jinx19',
      left: 200,
      top: 100,
    });
  });
});
