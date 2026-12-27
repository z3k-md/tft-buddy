// `bun test`. The question behind Explorer and an opened comp.
import { expect, test } from 'bun:test';
import { ref } from 'vue';
import { mountSetup, pending, settled } from '../testing';
import { useAnswers } from './answers';

/** `useAnswers` over questions and boards set by hand; each one asked waits to be answered. */
function answers() {
  const asked: ({ question: string } & ReturnType<typeof pending<string>>)[] = [];
  const question = ref('a');
  const boards = ref('one');
  const got = mountSetup(() =>
    useAnswers<string, string>(
      (q) => {
        asked.push({ question: q, ...pending() });
        return asked.at(-1)!.promise;
      },
      () => question.value,
      String,
      () => boards.value,
      ref(true)
    )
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
