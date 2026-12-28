import { expect, test } from 'bun:test';
import { Timings } from './perf';

const entry = (entryType: string, name: string, duration: number, more = {}) =>
  ({ entryType, name, duration, startTime: 100, ...more }) as unknown as PerformanceEntry;

test('entries are filed by what they measured', () => {
  const t = new Timings();
  t.entry(entry('measure', '<HexBoard> patch', 2.004));
  t.entry(entry('measure', '<HexBoard> patch', 3));
  t.entry(entry('measure', 'something else', 9));
  t.entry(entry('event', 'pointerdown', 24));
  const scripts = [
    { duration: 10, invoker: 'DIV.onclick', sourceFunctionName: '' },
    { duration: 40, invoker: 'Window.onpointermove', sourceFunctionName: 'onMove' },
  ];
  t.entry(entry('long-animation-frame', 'long-animation-frame', 60, { scripts }));
  t.entry(entry('long-animation-frame', 'long-animation-frame', 55, { scripts: [] }));
  expect(t.take(150)).toEqual([
    {
      kind: 'render',
      what: 'HexBoard patch',
      calls: [
        [2, 50],
        [3, 50],
      ],
    },
    { kind: 'input', what: 'pointerdown', calls: [[24, 50]] },
    { kind: 'slow_frame', what: 'onMove', calls: [[60, 50]] },
    { kind: 'slow_frame', what: 'no script', calls: [[55, 50]] },
  ]);
  expect(t.take(200)).toEqual([]);
});
