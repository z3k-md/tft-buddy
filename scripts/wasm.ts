// The planner as WebAssembly (crates/harness), for the browser harness and the UI's tests. Cargo
// makes it when it's out of date, and says so within half a second when it isn't.
import { spawn } from 'node:child_process';

const COMMAND = 'cargo build -p buddy-harness --target wasm32-unknown-unknown --profile harness';

export async function buildPlanner(): Promise<void> {
  const [cargo, ...args] = COMMAND.split(' ');
  const build = spawn(cargo, args, { stdio: 'inherit' });
  const code = await new Promise((done, failed) => build.on('error', failed).on('exit', done));
  // One killed by a signal has no code.
  if (code !== 0) throw new Error(`The planner didn't compile: ${COMMAND}`);
}
