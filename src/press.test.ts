// `bun test`. Telling a click from a drag.
import { expect, test } from 'bun:test';
import { createPress } from './press';

function pressed() {
  const said: string[] = [];
  const press = createPress<string>(
    (on) => said.push(`click ${on}`),
    () => said.push('drag'),
    () => said.push('ended')
  );
  const currentTarget = {
    setPointerCapture: (id: number) => said.push(`held ${id}`),
  } as unknown as Element;
  press.down({ screenX: 100, screenY: 50, pointerId: 7, currentTarget }, 'Mel');
  return { press, said };
}
const at = (screenX: number, screenY: number, buttons = 1) => ({ screenX, screenY, buttons });

test('a press let go where it was is a click on what it was on', () => {
  const { press, said } = pressed();
  press.move(at(102, 52));
  press.up();
  press.up();
  expect(said).toEqual(['held 7', 'ended', 'click Mel']);
});

test('a press that moves is one drag and no click', () => {
  const { press, said } = pressed();
  press.move(at(104, 50));
  press.move(at(140, 50));
  press.up();
  expect(said).toEqual(['held 7', 'ended', 'drag']);
});

test('a press released elsewhere is neither', () => {
  const { press, said } = pressed();
  press.move(at(300, 50, 0));
  press.up();
  expect(said).toEqual(['held 7', 'ended']);
});
