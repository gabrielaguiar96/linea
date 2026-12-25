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
  // Its file open, as WebView2's are, until its stdin ends (or for a minute, whatever becomes of this test).
  const holds = (dir: string) =>
    Bun.spawn([exe, "-e", `require("node:fs").openSync(process.argv[1] + "/held", "w"); console.log("held"); setTimeout(() => {}, 60_000); process.stdin.on("end", () => process.exit(0)).resume()`, dir], { stdin: "pipe", stdout: "pipe", stderr: "inherit" });
  const held = async (child: ReturnType<typeof holds>) => void (await child.stdout.getReader().read());
  const theirs = holds(other);
  try {
    const brief = holds(folder);
    await Promise.all([held(theirs), held(brief)]);
    // It ends a second after it was seen there, however long the look took to start.
    expect(await webviewsEnd(basename(folder), 15, () => void setTimeout(() => brief.stdin.end(), 1_000))).toBe("WAITED 1");
    expect(brief.exitCode).toBe(0);
    rmSync(join(folder, "held"));
    const stays = holds(folder);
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
