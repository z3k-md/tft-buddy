// For tests: a planner on the frozen Set 19 pack, so a refresh of `data/` changes none of them.
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { createMockBridge, type MockOptions } from './mock';

export const set19Bridge = (opts: MockOptions = {}) => createMockBridge({ ...opts, pack });

/** Its catalog, as Rust reads it. */
export const set19 = await set19Bridge().catalog();
