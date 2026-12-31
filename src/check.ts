// A minimal validator kit for the contracts the UI shares with Rust (planner/types.check.ts,
// api.check.ts): each Check returns its input typed, or throws with the path, and `same` makes
// the compiler hold a validator and its hand-written type to each other.

export type Check<V> = (x: unknown, path: string) => V;
export type Out<C> = C extends Check<infer V> ? V : never;
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;
/** Compiles only when the validator's output and the declared type accept each other. */
export const same = <A, B>(ok: Same<A, B>) => ok;

function fail(path: string, want: string, x: unknown): never {
  throw new Error(`${path}: expected ${want}, got ${JSON.stringify(x)?.slice(0, 120)}`);
}

export const str: Check<string> = (x, p) => (typeof x === 'string' ? x : fail(p, 'a string', x));
export const num: Check<number> = (x, p) =>
  typeof x === 'number' && Number.isFinite(x) ? x : fail(p, 'a number', x);
export const uint: Check<number> = (x, p) =>
  Number.isInteger(x) && (x as number) >= 0 ? (x as number) : fail(p, 'an unsigned integer', x);
export const bool: Check<boolean> = (x, p) =>
  typeof x === 'boolean' ? x : fail(p, 'a boolean', x);

export const nullable =
  <V>(c: Check<V>): Check<V | null> =>
  (x, p) =>
    x === null ? null : c(x, p);

export const array =
  <V>(c: Check<V>): Check<V[]> =>
  (x, p) =>
    Array.isArray(x) ? x.map((v, i) => c(v, `${p}[${i}]`)) : fail(p, 'an array', x);

/** Of one kind of value, by id. */
export const record =
  <V>(c: Check<V>): Check<Record<string, V>> =>
  (x, p) => {
    if (typeof x !== 'object' || x === null || Array.isArray(x)) return fail(p, 'an object', x);
    return Object.fromEntries(Object.entries(x).map(([k, v]) => [k, c(v, `${p}.${k}`)]));
  };

export const oneOf =
  <const L extends readonly string[]>(...values: L): Check<L[number]> =>
  (x, p) =>
    values.includes(x as string) ? (x as L[number]) : fail(p, values.join(' | '), x);

/** An object the UI only asks for: whether it's there, not what's in it. */
export const some: Check<object> = (x, p) =>
  typeof x === 'object' && x !== null ? x : fail(p, 'an object', x);

export type Shape = Record<string, Check<unknown>>;
type ObjectOf<S extends Shape> = { [K in keyof S]: Out<S[K]> };

/** Exactly these keys: a missing one, or one the type doesn't know, fails. */
export const object =
  <S extends Shape>(shape: S): Check<ObjectOf<S>> =>
  (x, p) => {
    if (typeof x !== 'object' || x === null || Array.isArray(x)) return fail(p, 'an object', x);
    const rec = x as Record<string, unknown>;
    for (const key of Object.keys(rec)) {
      if (!(key in shape)) fail(`${p}.${key}`, 'no such field', rec[key]);
    }
    for (const key of Object.keys(shape)) {
      if (!(key in rec)) fail(`${p}.${key}`, 'the field', undefined);
      shape[key]!(rec[key], `${p}.${key}`);
    }
    return x as ObjectOf<S>;
  };

/** An enum internally tagged with `kind`. */
export const tagged =
  <V extends Record<string, Shape>>(
    variants: V
  ): Check<{ [K in keyof V]: { kind: K } & ObjectOf<V[K]> }[keyof V]> =>
  (x, p) => {
    const kind = (x as { kind?: unknown } | null)?.kind;
    if (typeof kind !== 'string' || !(kind in variants)) {
      return fail(`${p}.kind`, Object.keys(variants).join(' | '), kind);
    }
    return object({ kind: oneOf(kind), ...variants[kind]! })(x, p) as never;
  };

const fixed =
  <V>(c: Check<V>, n: number): Check<V[]> =>
  (x, p) => {
    const out = array(c)(x, p);
    return out.length === n ? out : fail(p, `${n} entries`, x);
  };
export const pair = <V>(c: Check<V>) => fixed(c, 2) as Check<[V, V]>;
export const five = <V>(c: Check<V>) => fixed(c, 5) as Check<[V, V, V, V, V]>;
