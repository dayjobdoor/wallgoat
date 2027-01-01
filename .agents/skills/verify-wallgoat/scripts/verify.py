#!/usr/bin/env python3
"""Drives a real Wallgoat on macOS or Linux, apart from the one the user runs. See ../SKILL.md."""

import argparse
import datetime
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

REPO = Path(__file__).resolve().parents[4]
RUNS = REPO / "src-tauri/target/verify"
CURRENT = RUNS / "current.json"
# Its own identifier means its own config, and its own socket for the second launches. With the
# normal one, a command could reach the Wallgoat of the user.
IDENTIFIER = "dev.dayjobdoor.wallgoat.verify"
IS_MAC = sys.platform == "darwin"
# It also names the folder of web data and the settings of macOS, so it must differ as well.
PROGRAM = "wallgoat-verify"
# Seconds until something counts as broken. Only a failure takes that long, so it is generous: a busy
# computer needs ten times as long as an idle one.
PATIENCE = 60
SOCKET = Path(f"/tmp/{IDENTIFIER.replace('.', '_')}_si.sock")
# The settings have their title in the language of the system.
NAMES = {"wallpaper": ["Wallgoat"], "settings": ["Wallgoat Settings", "Wallgoat の設定"]}

# The page holds a connection to the server for as long as it lives. No timer: macOS stops those
# while windows cover the wallpaper.
PAGE = """<!doctype html><title>NAME</title>
<style>body{margin:0;height:100vh;display:grid;place-items:center;background:COLOR;color:#fff;
font:700 12vw system-ui}</style><h1>NAME</h1><script>
const load = Math.random().toString(36).slice(2, 8);
new EventSource(`ORIGIN/alive?page=NAME&load=${load}`);
</script>"""
COLORS = {"one": "#0a6", "two": "#a06"}


def fail(message):
    # Also into the evidence: when the cleanup fails as well, Python only prints that.
    if CURRENT.exists():
        run = json.loads(CURRENT.read_text())
        # Somebody may have deleted the folder by hand.
        if Path(run["evidence"]).exists():
            say(run, f"FAIL {message}")
    sys.exit(f"verify: {message}")


def page(name, origin):
    color = COLORS.get(name, "#06a")
    return PAGE.replace("NAME", name).replace("COLOR", color).replace("ORIGIN", origin)


def serve(port):
    alive = []

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            url = urlparse(self.path)
            if url.path == "/alive":
                query = {key: value[0] for key, value in parse_qs(url.query).items()}
                self.answer("text/event-stream", b": hello\n\n")
                self.wfile.flush()
                alive.append(query)
                try:
                    # Returns nothing once the page is gone.
                    self.connection.recv(1)
                except OSError:
                    pass
                alive.remove(query)
            elif url.path == "/live":
                self.answer("application/json", json.dumps([[one["page"], one["load"]] for one in alive]).encode())
            else:
                name = url.path.strip("/") or "root"
                self.answer("text/html; charset=utf-8", page(name, f"http://127.0.0.1:{port}").encode())

        # Without a length: the answer ends with the connection.
        def answer(self, kind, body):
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


def current():
    if not CURRENT.exists():
        fail("nothing was launched; run: verify.py launch")
    return json.loads(CURRENT.read_text())


def save(run):
    CURRENT.write_text(json.dumps(run, indent=2))


def command_of(pid):
    result = subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True, text=True)
    return result.stdout.strip()


def is_ours(run, key):
    """A process ID can be taken by another program later, so its command has to match too."""
    return bool(run.get(key)) and run["dir"] in command_of(run[key])


def say(run, text):
    print(text)
    with open(Path(run["evidence"]) / "transcript.txt", "a") as file:
        file.write(f"[{datetime.datetime.now():%H:%M:%S}] {text}\n")


def start_server(run):
    run["server"] = subprocess.Popen(
        # The folder is only for `is_ours`.
        [sys.executable, __file__, "serve", str(run["port"]), run["dir"]],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
    ).pid
    save(run)
    for _ in range(50):
        try:
            return urllib.request.urlopen(f"http://127.0.0.1:{run['port']}/one", timeout=1).close()
        except OSError:
            time.sleep(0.1)
    fail("the test server does not answer")


def stop(run, key):
    if is_ours(run, key):
        os.kill(run[key], signal.SIGTERM)
        for _ in range(50):
            if not is_ours(run, key):
                return
            time.sleep(0.1)
        os.kill(run[key], signal.SIGKILL)


def socket_owner():
    """Asks the system. Connecting would count as a second launch and open the settings. Linux has a
    name on the D-Bus instead of a socket, and there a second run ends by itself."""
    result = subprocess.run(["lsof", "-t", str(SOCKET)], capture_output=True, text=True)
    return int(result.stdout.split()[0]) if result.stdout.strip() else None


def app_env(run):
    # With XDG_CONFIG_HOME of the user, the app would save outside of its own home.
    kept = {key: value for key, value in os.environ.items() if not re.fullmatch("XDG_.*_HOME|LANGUAGE", key)}
    return {
        **kept,
        "HOME": run["home"],
        # First the folder with our own `open`: the app opens a report in the editor of the user.
        "PATH": f"{run['dir']}/bin{os.pathsep}{kept['PATH']}",
        # For Linux. macOS has a setting instead, see `start`.
        "LC_ALL": {"en": "en_US.UTF-8", "ja": "ja_JP.UTF-8"}[run["language"]],
    }


def reports(run):
    return sorted(Path(run["evidence"]).glob("wallgoat-report*"), key=lambda path: path.stat().st_mtime)


def live(run):
    """[page, load] of what lives now, the newest last. An older one is on its way out, see
    `wait_alone`."""
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{run['port']}/live", timeout=5) as answer:
            return json.load(answer)
    except OSError:
        return []


def windows(run):
    return windows_mac(run) if IS_MAC else windows_x11(run)


def windows_mac(run):
    script = """ObjC.import('CoreGraphics');
    JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(0, 0)))
      .filter(w => w.kCGWindowOwnerPID === %d))""" % run["app"]
    result = subprocess.run(["osascript", "-l", "JavaScript", "-e", script], capture_output=True, text=True)
    if result.returncode:
        fail(result.stderr.strip())
    return [
        {
            "id": w["kCGWindowNumber"],
            "name": w.get("kCGWindowName", ""),
            "layer": w["kCGWindowLayer"],
            "alpha": round(w["kCGWindowAlpha"], 2),
            "onscreen": bool(w.get("kCGWindowIsOnscreen")),
            "size": [w["kCGWindowBounds"]["Width"], w["kCGWindowBounds"]["Height"]],
        }
        for w in json.loads(result.stdout)
        if w.get("kCGWindowName") in sum(NAMES.values(), [])
    ]


def windows_x11(run):
    """As on macOS. A window below the others gets the layer -1."""
    def windows_now():
        # Fails when a window closes while it reads.
        result = subprocess.run(["xwininfo", "-root", "-tree"], capture_output=True, text=True)
        return result.returncode == 0 and result.stdout
    tree = poll(windows_now, "a list of windows", 10)
    found = []
    for window, name in re.findall(r'(0x[0-9a-f]+) "(.*?)": ', tree):
        if name not in sum(NAMES.values(), []):
            continue
        wanted = ["_NET_WM_PID", "_NET_WM_STATE", "_NET_WM_WINDOW_OPACITY"]
        about = subprocess.run(["xprop", "-id", window, *wanted], capture_output=True, text=True).stdout
        shape = subprocess.run(["xwininfo", "-id", window], capture_output=True, text=True).stdout
        # It may have closed since.
        size = re.search(r"Width: (\d+)\s+Height: (\d+)", shape)
        if not size or f"_NET_WM_PID(CARDINAL) = {run['app']}\n" not in about:
            continue
        opacity = re.search(r"OPACITY\(CARDINAL\) = (\d+)", about)
        found.append({
            "id": int(window, 16),
            "name": name,
            "layer": -1 if "_NET_WM_STATE_BELOW" in about else 0,
            "alpha": round(int(opacity[1]) / 0xffffffff, 2) if opacity else 1.0,
            "onscreen": "IsViewable" in shape,
            "size": [int(size[1]), int(size[2])],
        })
    return found


def capture(window, path):
    """False for a window that has just opened or closed."""
    command = ["screencapture", "-x", "-o", f"-l{window}"] if IS_MAC else ["import", "-window", str(window)]
    return subprocess.run([*command, str(path)], stderr=subprocess.DEVNULL).returncode == 0


def config_path(home):
    folder = "Library/Application Support" if IS_MAC else ".config"
    return Path(home) / folder / IDENTIFIER / "config.json"


def config(run):
    path = config_path(run["home"])
    return json.loads(path.read_text()) if path.exists() else {}


def poll(probe, wanted, timeout=PATIENCE, seen=lambda: ""):
    """Waits as long as this computer needs, where a fixed pause is too short for a slow one."""
    end = time.time() + timeout
    while True:
        if found := probe():
            return found
        if time.time() > end:
            fail(f"expected {wanted} within {timeout} s{seen()}")
        time.sleep(0.2)


def wait(run, name, old=None, timeout=PATIENCE):
    """Until this page is the newest one, in another load than the old one."""
    def load():
        newest, its_load = (live(run) or [("", "")])[-1]
        return newest == name and its_load != old and its_load
    wanted = f"page {name!r}" + (f" in another load than {old}" if old else "")
    return poll(load, wanted, timeout, lambda: f", live pages: {live(run)}")


def wait_alone(run, *names):
    """Until no page runs but these: one that stays after its window is gone costs memory, and may
    play sound. WebKit ends the process of a closed page late when windows cover it and the
    computer is busy, so this waits longer than anything else."""
    poll(lambda: [name for name, _ in live(run)] == list(names), f"no page but {list(names)}", 300, lambda: f", live pages: {live(run)}")


def layers(run):
    return [w["layer"] for w in windows(run) if w["name"] in NAMES["wallpaper"]]


GOALS = {
    "front": lambda run: 0 in layers(run),
    "behind": lambda run: layers(run) and max(layers(run)) < 0,
    "off": lambda run: not layers(run),
    "settings": lambda run: any(w["name"] in NAMES["settings"] and w["onscreen"] for w in windows(run)),
    "offline": lambda run: re.search("cannot reach|につながりません", (Path(run["evidence"]) / "app.log").read_text()),
}


def until(run, goal, timeout=PATIENCE):
    poll(lambda: GOALS[goal](run), goal, timeout, lambda: f", windows: {windows(run)}")


def start_app(run):
    with open(Path(run["evidence"]) / "app.log", "a") as log:
        run["app"] = subprocess.Popen(
            [run["program"]], env=app_env(run), stdout=log, stderr=log, start_new_session=True
        ).pid
    save(run)


def launch(args):
    if not IS_MAC and not os.environ.get("DISPLAY"):
        fail("this harness needs macOS or an X11 display")
    if CURRENT.exists():
        # Not `fail`: that would write into the evidence of the other run.
        sys.exit(f"verify: a run exists already ({CURRENT}); use it, or run: verify.py cleanup")
    if IS_MAC and (owner := socket_owner()):
        fail(f"process {owner} is verifying from another checkout; two runs cannot share one socket")

    build_env = {**os.environ, "TAURI_CONFIG": json.dumps({"identifier": IDENTIFIER})}
    built_at = time.time()
    subprocess.run(["cargo", "build", "--locked"], cwd=REPO / "src-tauri", env=build_env, check=True)

    target = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "src-tauri/target"))

    folder = RUNS / f"{datetime.datetime.now():%Y%m%d-%H%M%S}"
    home, evidence = folder / "home", folder / "evidence"
    (home / "Downloads").mkdir(parents=True)
    evidence.mkdir()
    program = folder / PROGRAM
    shutil.copy2(target / "debug/wallgoat", program)
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    run = {
        "dir": str(folder), "home": str(home), "evidence": str(evidence), "program": str(program),
        "port": port, "built_at": built_at, "language": args.language,
    }
    save(run)
    try:
        start(run, args)
    except BaseException:
        # Nobody else would take the test pages off the desktop.
        cleanup(None)
        raise


def start(run, args):
    folder = Path(run["dir"])
    opener = folder / "bin" / ("open" if IS_MAC else "xdg-open")
    opener.parent.mkdir()
    opener.write_text(f"#!/bin/sh\nexec cp \"$1\" '{run['evidence']}'\n")
    opener.chmod(0o755)
    # The recipes and the pictures would differ with the language of the user.
    if IS_MAC:
        subprocess.run(["defaults", "write", PROGRAM, "AppleLanguages", "-array", args.language], check=True)
    start_server(run)

    origin = f"http://127.0.0.1:{run['port']}"
    seed = {"sites": [{"url": f"{origin}/{name}", "title": name} for name in COLORS]}
    if args.config:
        # Only now, because the build may have taken minutes.
        soon = f"{datetime.datetime.now() + datetime.timedelta(seconds=80):%H:%M}"
        seed.update(json.loads(args.config.replace("ORIGIN", origin).replace("SOON", soon)))
    path = config_path(run["home"])
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(seed))
    site = folder / "local-page"
    site.mkdir()
    (site / "index.html").write_text(page("local", origin))

    start_app(run)
    load = wait(run, args.expect)
    say(run, f"ready: page {args.expect!r} (load {load}) is the wallpaper; evidence in {run['evidence']}")


def changed_at():
    """When somebody last changed a file that git knows and the build may use."""
    listed = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard", "src-tauri", "ui"],
        cwd=REPO, capture_output=True, text=True, check=True,
    ).stdout.splitlines()
    return max(path.stat().st_mtime for path in map(REPO.joinpath, listed) if path.is_file())


def doctor(_):
    run = current()
    checks = {
        "app runs": is_ours(run, "app"),
        "test server runs": is_ours(run, "server"),
        "commands reach it": is_ours(run, "app") and (not IS_MAC or socket_owner() == run["app"]),
        "built from the current sources": run["built_at"] >= changed_at(),
        "a wallpaper window exists": is_ours(run, "app") and any(w["name"] in NAMES["wallpaper"] for w in windows(run)),
        "a page lives": bool(live(run)),
    }
    for name, passed in checks.items():
        say(run, f"{'ok  ' if passed else 'FAIL'} {name}")
    sys.exit(not all(checks.values()))


def state(_):
    run = current()
    say(run, json.dumps({"live": live(run), "windows": windows(run), "config": config(run)}, indent=2))


def send(run, *args, cwd=None):
    if not is_ours(run, "app"):
        fail("the app does not run, so this command would start a new one")
    before = len(reports(run))
    result = subprocess.run([run["program"], *args], cwd=cwd, env=app_env(run), capture_output=True, text=True, timeout=60)
    say(run, f"$ wallgoat {' '.join(args)}\nstdout: {result.stdout}\nstderr: {result.stderr}\nexit: {result.returncode}")
    if args == ("diagnose",) and result.returncode == 0:
        poll(lambda: len(reports(run)) > before, "a report")
        say(run, f"report: {reports(run)[-1]}")
    return result


def cli(args):
    sys.exit(send(current(), *args.args).returncode)


def wait_command(args):
    run = current()
    say(run, f"live: page {args.page!r}, load {wait(run, args.page, args.not_load, args.timeout)}")


def until_command(args):
    run = current()
    until(run, args.goal, args.timeout)
    say(run, f"reached: {args.goal}")


def shot(args):
    run = current()
    path = Path(run["evidence"]) / f"{args.name}.png"
    pictures = []

    def is_settled():
        found = [w for w in windows(run) if w["name"] in NAMES[args.window]]
        if found and capture(found[0]["id"], path):
            pictures.append(path.read_bytes())
        return len(pictures) > 1 and pictures[-1] == pictures[-2]

    poll(is_settled, f"a {args.window} window that stops changing")
    say(run, f"screenshot: {path}")


def check(args):
    """What a machine can judge, from a fresh start to an empty desktop. Pictures still need an eye."""
    launch(args)
    run = current()

    def expect(what, passed):
        if not passed:
            fail(f"{what}; see {run['evidence']}")
        say(run, f"ok   {what}")

    def sites():
        return [site["url"] for site in config(run)["sites"]]

    try:
        for command, page_name, index in [("next", "two", 1), ("next", "one", 0), ("previous", "two", 1), ("random", "one", 0)]:
            send(run, command)
            wait(run, page_name)
            expect(f"{command} shows and saves {page_name}", config(run)["current"] == index)
        wait_alone(run, "one")
        expect("the page of a closed window is gone", True)
        send(run, "toggle")
        until(run, "off")
        wait_alone(run)
        expect("toggle takes the wallpaper and its page away", config(run)["enabled"] is False)
        send(run, "toggle")
        wait(run, "one")
        until(run, "behind")

        before = sites()
        for wrong, reason in [(["bogus"], "unknown command"), (["add", "ftp://example.org"], "unsupported URL scheme")]:
            result = send(run, *wrong)
            expect(f"{' '.join(wrong)} is refused", result.returncode == 2 and reason in result.stderr)
        send(run, "wallgoat://add?url=https%3A%2F%2Fexample.org")
        until(run, "settings")
        expect("a refused address or a link adds no site", sites() == before)

        load = wait(run, "one")
        send(run, "browse")
        until(run, "front")
        send(run, "browse")
        until(run, "behind")
        expect("browsing mode keeps the page", wait(run, "one") == load)
        send(run, "reload")
        wait(run, "one", load)
        expect("reload loads again", True)

        send(run, "add", f"http://127.0.0.1:{run['port']}/three")
        wait(run, "three")
        send(run, "add", "./local-page", cwd=run["dir"])
        wait(run, "local")
        index = Path(run["dir"]) / "local-page/index.html"
        index.write_text(index.read_text().replace("page=local", "page=edited"))
        wait(run, "edited")
        expect("a website and a folder are added, and the folder follows its files", len(sites()) == len(before) + 2)

        send(run, "add-page")
        send(run, "diagnose")
        expect("a page can only be added while browsing", "\nproblem: turn browsing mode on first\n" in reports(run)[-1].read_text())
        send(run, "browse")
        until(run, "front")
        send(run, "browse")
        until(run, "behind")
        send(run, "diagnose")
        expect("no problem is left", "\nproblem: none\n" in reports(run)[-1].read_text())

        stop(run, "app")
        start_app(run)
        wait(run, "edited")
        expect("a new start shows the same site", len(sites()) == len(before) + 2)
    finally:
        cleanup(None)


def server(args):
    run = current()
    stop(run, "server")
    if args.action == "start":
        start_server(run)
    say(run, f"test server: {args.action}")


def remove(path):
    def is_gone():
        # The processes of the browser engine end after the app, and may still write.
        shutil.rmtree(path, ignore_errors=True) if path.is_dir() else path.unlink(missing_ok=True)
        return not path.exists()
    poll(is_gone, f"{path} to go away", 20)


def cleanup(_):
    run = current()
    stop(run, "app")
    stop(run, "server")
    left = [key for key in ("app", "server") if is_ours(run, key)]
    if left:
        fail(f"still running: {left}")
    for path in Path(run["dir"]).glob("*"):
        if path.name != "evidence":
            remove(path)
    SOCKET.unlink(missing_ok=True)
    if IS_MAC:
        subprocess.run(["defaults", "delete", PROGRAM], stderr=subprocess.DEVNULL)
        (Path.home() / f"Library/Preferences/{PROGRAM}.plist").unlink(missing_ok=True)
    for folder in (Path.home() / "Library/WebKit", Path.home() / "Library/Caches", Path(tempfile.gettempdir())):
        remove(folder / PROGRAM)
    # Last, so a cleanup that was cut short can run again.
    CURRENT.unlink()
    print(f"stopped; evidence kept in {run['evidence']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)

    def add(name, function, **kwargs):
        command = commands.add_parser(name, **kwargs)
        command.set_defaults(run=function)
        return command

    command = add("launch", launch, help="build, start, and wait until a page is the wallpaper")
    command.add_argument("--config", help="JSON merged into config.json; ORIGIN is the test server, SOON a time in the next 20 to 80 seconds")
    command.add_argument("--expect", default="one", help="the page that shows first")
    command.add_argument("--language", default="en", choices=["en", "ja"], help="of the app, whatever the system speaks")
    add("check", check, help="launch, drive what needs no eye, clean up").set_defaults(config=None, expect="one", language="en")
    add("doctor", doctor, help="is this run worth driving?")
    add("state", state, help="live pages, windows and saved config")
    add("cli", cli, help="a second launch, as a user types it").add_argument("args", nargs=argparse.REMAINDER)
    command = add("wait", wait_command, help="wait until this page is the newest one")
    command.add_argument("page")
    command.add_argument("--timeout", type=float, default=PATIENCE)
    command.add_argument("--not-load", help="the load before a reload, which does not count")
    command = add("until", until_command, help="wait until the wallpaper or the settings are where a command puts them")
    command.add_argument("goal", choices=GOALS)
    command.add_argument("--timeout", type=float, default=PATIENCE)
    command = add("shot", shot, help="screenshot of one window once it stops changing, also when others cover it")
    command.add_argument("window", choices=NAMES)
    command.add_argument("name")
    add("server", server, help="take the test server away, or bring it back").add_argument("action", choices=["start", "stop"])
    add("cleanup", cleanup, help="stop what this run started and keep the evidence")
    command = add("serve", lambda args: serve(args.port))
    command.add_argument("port", type=int)
    command.add_argument("dir")
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
