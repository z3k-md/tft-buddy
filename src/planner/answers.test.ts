// `bun test`. The questions behind a search and the board that's up.
import { expect, test } from 'bun:test';
import { ref } from 'vue';
import { mountSetup, pending, settled } from '../testing';
import { useAnswers } from './answers';

/** `useAnswers` over questions and boards set by hand; each one asked waits to be answered. */
function answers() {
  const asked: ({ question: string } & ReturnType<typeof pending<string | null>>)[] = [];
  const question = ref('a');
  const boards = ref('one');
  const got = mountSetup(() =>
    useAnswers<string, string | null>({
      question: () => question.value,
      ask(q) {
        asked.push({ question: q, ...pending() });
        return asked.at(-1)!.promise;
      },
      boards: () => boards.value,
      active: ref(true),
    })
  ).result;
  return { ...got, asked, question, boards };
}

test("an answer from the old boards isn't kept for the new ones", async () => {
  const { asked, question, boards, result } = answers();
  await settled();
  boards.value = 'two';
  question.value = 'b';
  await settled();
  asked[0].resolve('a from one');
  await settled();
  asked[1].resolve('b from two');
  await settled();
  question.value = 'a';
  await settled();
  expect(asked.map((a) => a.question)).toEqual(['a', 'b', 'a']);
  asked[2].resolve('a from two');
  await settled();
  expect(result.value).toBe('a from two');
});

test('a question left and come back to is asked once, and its answer shown', async () => {
  const { asked, question, result, busy } = answers();
  await settled();
  question.value = 'b';
  await settled();
  question.value = 'a';
  await settled();
  asked[0].resolve('a');
  await settled();
  expect(asked.map((a) => a.question)).toEqual(['a']);
  expect([result.value, busy.value]).toEqual(['a', false]);
});

test('a null answer is kept like any other', async () => {
  const { asked, question, result, busy } = answers();
  await settled();
  asked[0].resolve(null);
  await settled();
  question.value = 'b';
  await settled();
  asked[1].resolve('b');
  await settled();
  question.value = 'a';
  await settled();
  expect([asked.length, result.value, busy.value]).toEqual([2, null, false]);
});

test('a failed question says why, and a retry asks it again', async () => {
  const { asked, result, error, busy, retry } = answers();
  await settled();
  asked[0].reject('the boards are gone');
  await settled();
  expect([result.value, error.value, busy.value]).toEqual([null, 'the boards are gone', false]);
  retry();
  await settled();
  expect([error.value, busy.value]).toEqual(['', true]);
  asked[1].resolve('here');
  await settled();
  expect([result.value, error.value, busy.value]).toEqual(['here', '', false]);
});
