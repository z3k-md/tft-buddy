// Runs before `bun test` (bunfig.toml): the UI's tests plan with the app's own planner.
import { buildPlanner } from './wasm';

await buildPlanner();
