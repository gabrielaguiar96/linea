// When run-app.ts refuses to open the app: every case ends before anything starts.
import { expect, setDefaultTimeout, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

function refused(env: Record<string, string>): { code: number; said: string } {
  const clean = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("LINEA_")));
  // A binary that is not there: were the refusal to break, there would still be nothing to open.
  const out = Bun.spawnSync(["bun", join(import.meta.dir, "run-app.ts"), "true"], { env: { ...clean, LINEA_APP_BIN: "/nonexistent/linea", ...env }, stdout: "pipe", stderr: "pipe" });
  return { code: out.exitCode, said: out.stderr.toString() };
}

test("with no permission and no background run, the window is refused", () => {
  const { code, said } = refused({});
  expect(code).toBe(2);
  expect(said).toContain("LINEA_ALLOW_WINDOWS=1");
});

test("a background run is 1, and on macOS", () => {
  expect(refused({ LINEA_BACKGROUND: "0" }).said).toContain("must be 1 or unset");
  const { code, said } = refused({ LINEA_BACKGROUND: "1" });
  expect(code).toBe(2);
  // On macOS it passes the permission, and stops at the missing binary.
  expect(said).toContain(process.platform === "darwin" ? "missing /nonexistent/linea" : "runs only on macOS");
});

test.if(process.platform === "darwin")("a background run never reaches YouTube", () => {
  const { code, said } = refused({ LINEA_BACKGROUND: "1", LINEA_SYNC_OFFLINE: "0" });
  expect(code).toBe(2);
  expect(said).toContain("LINEA_SYNC_OFFLINE=0 is refused");
});

test.if(process.platform === "darwin")("a build that would not stay out of sight is never opened", () => {
  const dir = mkdtempSync(join(tmpdir(), "linea-run-app-"));
  try {
    const old = join(dir, "linea");
    writeFileSync(old, "a build without the seam");
    const { code, said } = refused({ LINEA_BACKGROUND: "1", LINEA_APP_BIN: old });
    expect(code).toBe(2);
    expect(said).toContain("does not know LINEA_BACKGROUND");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
