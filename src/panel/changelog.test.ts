import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { newest } from './changelog';

test('the newest release is the top one, with wrapped lines joined', () => {
  const text =
    '# Changelog\n\nIntro.\n\n## 0.2.0\n\n- One\n- Two goes\n  on\n\n## 0.1.0\n\n- Old\n';
  expect(newest(text)).toEqual({ version: '0.2.0', notes: ['One', 'Two goes on'] });
  expect(newest(text.replaceAll('\n', '\r\n'))).toEqual(newest(text));
  expect(newest('# Changelog\n')).toBeNull();
});

test('the changelog in the repo has notes to show', () => {
  const release = newest(readFileSync('CHANGELOG.md', 'utf8'));
  expect(release?.version).toMatch(/^\d+\.\d+\.\d+$/);
  expect(release?.notes.length).toBeGreaterThan(0);
});
