/**
 * What Rust tells of by itself and also answers when asked, the newest of the two: an answer still on its way as something was
 * told is from before it, and would put back what is no more.
 */
export function newest<T>(takes: (value: T) => void) {
  let told = 0;
  return {
    told(value: T) {
      told += 1;
      takes(value);
    },
    /** Nothing changes if Rust does not answer. */
    async asked(answer: Promise<T>) {
      const before = told;
      const value = await answer.catch(() => null);
      if (value !== null && told === before) takes(value);
    },
  };
}
