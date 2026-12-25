// WebView2's processes (Windows): they outlive the app by a moment, and hold the files of their folder until they end.

/** It says `THERE <n>` once it has looked. Its answer is one line: `WAITED <n>`, and ` LEFT <pids>` with what was still there after the wait, and is ended now. */
const SCRIPT = `
$ErrorActionPreference = 'Stop'
function Mine { @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:LINEA_FOLDER) } | ForEach-Object { [int]$_.ProcessId }) }
function Gone([int[]]$ids) { if ($ids.Count) { Wait-Process -Id $ids -Timeout $env:LINEA_WITHIN_S -ErrorAction SilentlyContinue } }
$there = @(Mine)
[Console]::Out.WriteLine("THERE $($there.Count)")
Gone $there
$left = @(Mine)
if ($left.Count) {
  Stop-Process -Id $left -Force -ErrorAction SilentlyContinue
  Gone $left
}
"WAITED $($there.Count)" + $(if ($left.Count) { " LEFT $($left -join ',')" } else { '' })
`;

/** Waits for the end of every WebView2 process whose folder is in `folder` (a name no other folder has: `mkdtemp`'s), each by
 *  its own handle. One still there after `withinS` is ended by its id. Answers with what it saw, or why it could not look.
 *  `looked` is called when it knows which ones are there: PowerShell alone can take seconds to start. */
export async function webviewsEnd(folder: string, withinS = 15, looked = () => {}): Promise<string> {
  const look = Bun.spawn(["powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand", Buffer.from(SCRIPT, "utf16le").toString("base64")], {
    env: { ...process.env, LINEA_FOLDER: folder, LINEA_WITHIN_S: String(withinS) },
    stdin: "ignore",
    stdout: "pipe",
    stderr: "pipe",
  });
  const listen = async () => {
    const decoder = new TextDecoder();
    let said = "";
    let told = false;
    for await (const part of look.stdout) {
      said += decoder.decode(part, { stream: true });
      if (told || !/^THERE \d+\r?\n/m.test(said)) continue;
      told = true;
      looked();
    }
    return said;
  };
  const [said, wrong] = await Promise.all([listen(), new Response(look.stderr).text(), look.exited]);
  return /^WAITED.*/m.exec(said)?.[0].trim() ?? `not looked at: exit ${look.exitCode}, ${wrong.trim().slice(0, 300)}`;
}
