// What the planner says in words.

/** "unit" for one, "units" for any other number. */
export const plural = (n: number, one: string, many = `${one}s`) => (n === 1 ? one : many);
