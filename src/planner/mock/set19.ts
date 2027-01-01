// For tests: a planner on the frozen Set 19 pack, so a refresh of `data/` changes none of them.
import gamedata from '../../../crates/planner/tests/fixtures/gamedata.set19.json';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { createMockBridge } from './mock';

export const set19Bridge = () => createMockBridge({ pack, gamedata });

/** Its catalog, as Rust reads it. */
export const set19 = await set19Bridge().catalog();
