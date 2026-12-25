#!/usr/bin/env python3
"""Runs the tests, several groups side by side, and only those whose program changed since they last passed.

    ./check.py          what changed
    ./check.py --all    everything with all its seeds, whatever passed before: for changes to how worlds are made
    ./check.py tiles view      only these packages

The same seed gives the same world, so a test program that is the same to the byte gives the same answer.
Content is part of the programs: a changed entry runs all tests that read it again.
"""
import hashlib, json, os, re, resource, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
SIDE_BY_SIDE = int(os.environ.get("CHECKS", 3))
# The longest first, so that none is left running alone at the end.
SLOW = ["worlds", "pictures", "pa_tiles", "rules", "seeds", "creatures", "insides", "real", "pa_graph", "models"]


def build(packages):
    which = [x for p in packages for x in ("-p", f"pa_{p}")] or ["--workspace"]
    out = subprocess.run(
        ["cargo", "test", *which, "--lib", "--bins", "--tests", "--no-run", "--message-format=json-render-diagnostics"],
        cwd=HERE, stdout=subprocess.PIPE, text=True)
    if out.returncode:
        sys.exit("it does not compile")
    for line in out.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m.get("executable"):
            yield m["target"]["name"], Path(m["manifest_path"]).parent, Path(m["executable"])


def slow(text):
    """The tests that took more than ten seconds."""
    all_of_them = ((float(t), name) for name, t in re.findall(r"^test (\S+) \.\.\. .*<([\d.]+)s>", text, re.M))
    return sorted((x for x in all_of_them if x[0] > 10), reverse=True)


def main():
    args = sys.argv[1:]
    everything = "--all" in args
    programs = list(build([a for a in args if a != "--all"]))
    store = programs[0][2].parents[2] / "passed.json"
    passed = json.loads(store.read_text()) if store.exists() else {}
    todo = []
    for name, home, exe in programs:
        key = f"{home.name}/{name}/{'main' if exe.name.startswith(name + '-') else ''}"
        mark = hashlib.sha256(exe.read_bytes()).hexdigest()
        if everything or passed.get(key) != mark:
            todo.append((name, home, exe, key, mark))
    todo.sort(key=lambda t: SLOW.index(t[0]) if t[0] in SLOW else len(SLOW))

    env = {"RUSTC_BOOTSTRAP": "1"} | ({"FULL": "1"} if everything else {})

    def run(t):
        name, home, exe, key, mark = t
        start = time.time()
        # Puzzles alone would take minutes more: `cargo test -p pa_graph --release -- --ignored`.
        extra = ["--include-ignored"] if everything and home.name != "graph" else []
        # The names of slow tests come with their time.
        r = subprocess.run([exe, "-Zunstable-options", "--report-time", *extra], cwd=home, env=os.environ | env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(f"{'ok  ' if r.returncode == 0 else 'FAIL'} {home.name}/{name} {time.time() - start:.0f} s", flush=True)
        for took, test in slow(r.stdout):
            print(f"       {took:5.0f} s  {test}", flush=True)
        if r.returncode:
            # At once, so that it can be mended while the rest runs.
            print(r.stdout[r.stdout.find("failures:"):], flush=True)
        return r, key, mark

    start = time.time()
    with ThreadPoolExecutor(SIDE_BY_SIDE) as pool:
        done = list(pool.map(run, todo))
    bad = [r for r, _, _ in done if r.returncode]
    for r, key, mark in done:
        if r.returncode == 0:
            passed[key] = mark
        else:
            passed.pop(key, None)
    store.write_text(json.dumps(passed, indent=1))
    cpu = resource.getrusage(resource.RUSAGE_CHILDREN)
    print(f"{len(done)} groups run, {len(programs) - len(done)} unchanged, {len(bad)} failed, "
          f"{time.time() - start:.0f} s, {cpu.ru_utime + cpu.ru_stime:.0f} s of processor time")
    sys.exit(bool(bad))


main()
