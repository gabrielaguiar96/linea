// A stand-in for WebView2's process: any program under its name, told of a folder as it is.
import { expect, test } from "bun:test";
import { copyFileSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { webviewsEnd } from "./webviews";

test.if(process.platform === "win32")("a folder goes at the first try once the webviews over it end, and one that stays is ended", async () => {
  const [bin, folder, other] = ["bin", "mine", "other"].map((name) => mkdtempSync(join(tmpdir(), `linea-webviews-${name}-`)));
  const exe = join(bin, "msedgewebview2.exe");
  copyFileSync(process.execPath, exe);
  // Its file open, as WebView2's are, for `ms`.
  const holds = (dir: string, ms: number) =>
    Bun.spawn([exe, "-e", `require("node:fs").openSync(process.argv[1] + "/held", "w"); console.log("held"); setTimeout(() => {}, ${ms})`, dir], { stdin: "ignore", stdout: "pipe", stderr: "inherit" });
  const held = async (child: ReturnType<typeof holds>) => void (await child.stdout.getReader().read());
  const theirs = holds(other, 60_000);
  try {
    const brief = holds(folder, 3_000);
    await Promise.all([held(theirs), held(brief)]);
    expect(await webviewsEnd(basename(folder))).toBe("WAITED 1");
    expect(brief.exitCode).toBe(0);
    rmSync(join(folder, "held"));
    const stays = holds(folder, 60_000);
    await held(stays);
    expect(await webviewsEnd(basename(folder), 1)).toBe(`WAITED 1 LEFT ${stays.pid}`);
    rmSync(folder, { recursive: true });
    expect(await webviewsEnd(basename(folder))).toBe("WAITED 0");
    expect([theirs.exitCode, theirs.signalCode, readdirSync(other)]).toEqual([null, null, ["held"]]);
  } finally {
    theirs.kill();
    await theirs.exited;
    for (const dir of [bin, folder, other]) rmSync(dir, { recursive: true, force: true });
  }
}, 60_000);
