import { expect, test } from "bun:test";
import { okWith } from "./ctl-ok";

test("a_failed_command_says_itself_and_the_apps_answer", async () => {
  const ok = okWith(async () => ({ code: 1, output: { error: "the page did not follow the drag" } }));
  await expect(ok("window", "--drag", "1340x480")).rejects.toThrow('linea-ctl window --drag 1340x480: exit 1, {"error":"the page did not follow the drag"}');
  expect(await okWith(async () => ({ code: 0, output: { width: 1 } }))("window")).toEqual({ width: 1 });
});
