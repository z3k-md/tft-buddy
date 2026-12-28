// Checks that the fixtures Rust is held to match Settings and Status in api.ts: run with
// `bun test`. The validators are in api.check.ts.

import { test } from 'bun:test';
import fixture from '../src-tauri/tests/fixtures/settings.json';
import statuses from '../src-tauri/tests/fixtures/statuses.json';
import { settings, status } from './api.check';
import { array } from './check';

test('the settings fixture matches api.ts', () => {
  settings(fixture, 'settings.json');
});

test('the statuses Rust sends match api.ts', () => {
  array(status)(statuses, 'statuses.json');
});
