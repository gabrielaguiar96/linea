// A control command that must work: its failure says the command and what the app answered, which a bare exit code
// does not (a CI log has nothing else to go by).

/** The output of a command that exited with 0; any other exit is an error that says it all. */
export function answered(argv: readonly string[], { code, output }: { code: number; output: unknown }): unknown {
  if (code !== 0) throw new Error(`linea-ctl ${argv.join(" ")}: exit ${code}, ${JSON.stringify(output)}`);
  return output;
}

/** `ctl` as a step of a test: resolves with the output, fails with the app's own words. */
export const okWith =
  (ctl: (...argv: string[]) => Promise<{ code: number; output: unknown }>) =>
  async (...argv: string[]): Promise<unknown> =>
    answered(argv, await ctl(...argv));
