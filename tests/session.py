"""Run against a release profile example as a non-root Linux user."""
import json
import os
from pathlib import Path
import re
import select
import subprocess as sp
import sys
import tempfile
import time

TIMEOUT = 10
SESSION = "rust-prof"
PROBES = {"span_new", "span_enter", "span_exit", "span_close", "span_record", "event"}


def command(*args, stdin=None, check=True, timeout=TIMEOUT):
    try:
        result = sp.run(args, input=stdin, capture_output=True, text=True, timeout=timeout)
    except sp.TimeoutExpired as exc:
        raise RuntimeError(args, exc.stdout, exc.stderr) from exc
    if check and result.returncode:
        raise RuntimeError(result)
    return result


def wait_for(daemon, args, ready):
    deadline = time.monotonic() + TIMEOUT
    while True:
        if daemon.poll() is not None:
            raise RuntimeError(daemon.args, daemon.returncode)
        result = command(*args, check=False, timeout=max(0.001, deadline - time.monotonic()))
        if not result.returncode and ready(result.stdout):
            return
        if time.monotonic() + 0.06 >= deadline:
            raise TimeoutError(result)
        time.sleep(0.05)


def registered(output, pid):
    for block in re.split(r"(?im)^[^\w\n]*(?:PID:|Process)\s+", output)[1:]:
        if block.split()[0].rstrip(":") == str(pid):
            return PROBES <= set(re.findall(r"rust_tracing:(\w+)", block))
    return False


def phase(app, name, count):
    app.stdin.write(name + "\n")
    app.stdin.flush()
    if not select.select([app.stdout], [], [], TIMEOUT)[0]:
        raise TimeoutError(app.args, name)
    line = app.stdout.readline()
    if line != f"done {name} {count}\n":
        raise RuntimeError(app.args, name, count, line)
    print(line, end="")


def terminate(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(TIMEOUT)
        except sp.TimeoutExpired:
            proc.kill()
            proc.wait(TIMEOUT)
            raise


def capture(binary, home, daemon, log):
    trace = home / "trace"
    app = sp.Popen([binary], stdin=sp.PIPE, stdout=sp.PIPE, stderr=log, text=True)
    created = False
    try:
        wait_for(daemon, ("lttng", "list", "--userspace"), lambda s: registered(s, app.pid))
        phase(app, "before", 0)
        version = command("babeltrace2", "--version").stdout
        major, minor = map(int, re.search(r"(\d+)\.(\d+)", version).groups())
        options = []
        if (major, minor) < (2, 1) and "--trace-format" in command("lttng", "create", "--list-options").stdout:
            options.append("--trace-format=ctf-1.8")
        command("lttng", "--no-sessiond", "create", SESSION, f"--output={trace}", *options)
        created = True
        enable = ("lttng", "enable-event", "-u", "rust_tracing:*")
        command(*enable)
        command("lttng", "add-context", "-u", "-t", "vpid", "-t", "vtid")
        command("lttng", "start", SESSION)
        phase(app, "during", 2)
        command("lttng", "disable-event", "-u", "rust_tracing:*")
        phase(app, "off", 0)
        command(*enable)
        phase(app, "again", 2)
        rest, _ = app.communicate(timeout=TIMEOUT)
        if rest or app.returncode:
            raise RuntimeError(app.args, app.returncode, rest)
        command("lttng", "stop", SESSION)
    finally:
        try:
            terminate(app)
        finally:
            if created:
                command("lttng", "destroy", SESSION)
    result = command("babeltrace2", "--clock-seconds", trace)
    try:
        validate(result.stdout, app.pid)
    except Exception:
        print(result, file=sys.stderr)
        raise


# Babeltrace prints integer and quoted string fields, including a quoted JSON object.
FIELD = re.compile(r'(\w+) = ("(?:[^"\\]|\\.)*"|\d+)')


def records(output, pid):
    for line in output.splitlines():
        if "rust_tracing:" not in line:
            continue
        fields = {key: json.loads(value) for key, value in FIELD.findall(line)}
        if fields["vpid"] != pid:
            continue
        seconds, fraction = re.match(r"\[(\d+)\.(\d+)\]", line).groups()
        stamp = int(seconds) * 10**9 + int(fraction.ljust(9, "0"))
        probe = re.search(r"rust_tracing:(\w+):", line)[1]
        yield stamp, probe, fields


def validate(output, pid):
    events = iter(records(output, pid))
    for phase_name in ("during", "again"):
        stacks = {}
        born = {}
        durations = []

        def take(probe, name, tid, span, parent, data=None):
            stamp, actual, f = next(events)
            assert actual == probe and f["level"] == "INFO"
            assert f["target"] == "profile" and f["name"]
            if name:
                assert f["name"] == name
            if tid is not None:
                assert f["vtid"] == tid
            if span is not None:
                assert f["span_id"] == span
            assert f["parent_id"] == parent
            if data is None:
                assert "fields_json" not in f
            else:
                assert json.loads(f["fields_json"]) == data
            key = (pid, f["vtid"], f["span_id"])
            if probe == "span_new":
                born[f["span_id"]] = stamp
            elif probe == "span_enter":
                stacks.setdefault(key, []).append(stamp)
            elif probe == "span_exit":
                durations.append((name, f["vtid"], "entered", stamp - stacks[key].pop()))
            elif probe == "span_close":
                durations.append((name, f["vtid"], "lifetime", stamp - born.pop(span)))
            return f

        root = take("span_new", "request", pid, None, 0, {"phase": phase_name})["span_id"]
        assert root != 0
        take("span_enter", "request", pid, root, 0)
        work = take("span_new", "work", pid, None, root, {})["span_id"]
        assert work not in (0, root)
        for index in range(2):
            tid = take("span_enter", "work", None, work, root)["vtid"]
            assert (tid == pid) == (index == 0)
            take("event", None, tid, work, root,
                 {"phase": phase_name, "bytes": 42, "counter": str(index)})
            take("span_exit", "work", tid, work, root)
        take("event", None, pid, work, root, {"phase": phase_name, "kind": "explicit"})
        take("event", None, pid, 0, 0, {"phase": phase_name, "kind": "root"})
        take("span_record", "request", pid, root, 0, {"status": 200})
        take("span_close", "work", pid, work, root)
        take("span_exit", "request", pid, root, 0)
        take("span_close", "request", pid, root, 0)
        assert not born and not any(stacks.values())
        for name, tid, kind, ns in durations:
            assert ns >= 0
            print(f"{phase_name} {name} tid={tid} {kind}={ns} ns")
    assert next(events, None) is None


def run(binary, home):
    os.environ.update(LTTNG_HOME=str(home), LC_ALL="C")
    offline = command(binary, stdin="offline\n")
    if offline.stdout != "done offline 0\n":
        raise RuntimeError(offline)
    print(offline.stdout, end="")
    listing = ("lttng", "list")
    if not command(*listing, check=False).returncode:
        raise RuntimeError("Unexpected existing session daemon; use an isolated user")
    with tempfile.TemporaryFile(dir=home) as log:
        daemon = sp.Popen(["lttng-sessiond"], stdout=log, stderr=log)
        try:
            try:
                wait_for(daemon, listing, lambda _: True)
                capture(binary, home, daemon, log)
            finally:
                terminate(daemon)
                if not command(*listing, check=False).returncode:
                    raise RuntimeError("Session daemon still reachable")
        except Exception:
            log.seek(0)
            print(log.read().decode(errors="replace"), file=sys.stderr)
            raise


if __name__ == "__main__":
    if os.geteuid() == 0 or not __debug__:
        sys.exit("Run as a non-root user with assertions enabled")
    base = Path(os.getenv("TMPDIR") or Path.home() / "tmp") / "opencode"
    base.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=base, prefix="ust-") as tmp:
        run(sys.argv[1], Path(tmp).resolve())
