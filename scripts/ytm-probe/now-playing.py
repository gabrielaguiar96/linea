"""What the system calls "now playing" during a run of the probe on a Mac someone is using: whose it is
(nobody's, the probe's or another app's) and whether it plays. Never a title, an artist or another app's
name. Reads mediaremote-adapter's `stream --no-diff`; the probe takes that place whenever it plays (measured),
so it is ended as soon as another app plays, before its next song.   ... | now-playing.py <probe pid file> <out>"""
import json, os, signal, sys, time

pid_file, out = sys.argv[1], open(sys.argv[2], "a")
last = None
for line in sys.stdin:
    try:
        now = json.loads(line).get("payload") or {}
    except ValueError:
        continue
    names = f"{now.get('bundleIdentifier')} {now.get('parentApplicationBundleIdentifier')}"
    who = "nobody" if not now.get("bundleIdentifier") else "probe" if "WebKit" in names or "ytm_probe" in names else "other"
    said = (who, bool(now.get("playing")))
    if said != last:
        print(json.dumps({"at": int(time.time() * 1000), "who": who, "playing": said[1]}), file=out, flush=True)
    if said == ("other", True):
        print(json.dumps({"at": int(time.time() * 1000), "ended": "another app plays"}), file=out, flush=True)
        try:
            os.kill(int(open(pid_file).read()), signal.SIGKILL)
        except (OSError, ValueError):
            pass
    last = said
