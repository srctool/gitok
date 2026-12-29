"""Run one Gitok Dev GUI benchmark. Redirect stdout to save the JSON report."""
import argparse
import datetime
import json
import os
import platform
from pathlib import Path
import statistics
import subprocess
import sys
import time


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def sample(pid):
    """Cumulative process CPU seconds and resident bytes."""
    if sys.platform == "darwin":
        cpu, rss = output("ps", "-p", str(pid), "-o", "time=", "-o", "rss=").split()
        minutes, seconds = cpu.split(":")
        return int(minutes) * 60 + float(seconds), int(rss) * 1024
    if sys.platform == "win32":
        data = output("powershell", "-NoProfile", "-Command",
                      f"Get-Process -Id {pid} | Select-Object CPU,WorkingSet64 | ConvertTo-Json")
        proc = json.loads(data)
        return proc["CPU"], proc["WorkingSet64"]
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    ticks = int(fields[11]) + int(fields[12])
    return ticks / os.sysconf("SC_CLK_TCK"), int(fields[21]) * os.sysconf("SC_PAGE_SIZE")


def idle(pid):
    start = time.monotonic()
    cpu, rss = sample(pid)
    samples = [rss]
    for _ in range(3):
        time.sleep(2)
        end_cpu, rss = sample(pid)
        samples.append(rss)
    elapsed = time.monotonic() - start
    if elapsed >= 9:
        raise RuntimeError("idle sampling exceeded the idle window")
    return dict(seconds=round(elapsed, 3), cpu_percent=round(100 * (end_cpu - cpu) / elapsed, 3),
                rss_bytes=samples, median_mb=statistics.median(samples) / 1_000_000)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", action="store_true", help="use optimized Gitok Dev")
    args = parser.parse_args()
    os.chdir(Path(__file__).resolve().parents[1])
    report = dict(timestamp=datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
                  platform=platform.platform(), cpu=platform.processor(), cores=os.cpu_count(),
                  git=output("git", "--version"), rust=output("rustc", "--version"),
                  base=output("git", "rev-parse", "HEAD"), profile="release" if args.release else "dev",
                  cache="fresh settings and fixture, OS caches retained, warmed repo switches")
    if sys.platform == "darwin":
        report.update(os_version=output("sw_vers", "-productVersion"),
                      model=output("sysctl", "-n", "hw.model"),
                      cpu=output("sysctl", "-n", "machdep.cpu.brand_string"),
                      memory_bytes=int(output("sysctl", "-n", "hw.memsize")))
    command = ["cargo", "test", "--locked", "-p", "gitok-app", "--test", "flows"]
    if args.release:
        command.append("--release")
    command.extend(["--", "run"])
    with subprocess.Popen(command, env=dict(os.environ, GITOK_BENCHMARK="1"),
                          stdout=subprocess.PIPE, text=True) as child:
        for line in child.stdout:
            if line.startswith("GITOK_IDLE "):
                report["idle"] = idle(int(line.split()[1]))
            elif line.startswith("GITOK_RESULT "):
                report["gui"] = json.loads(line.split(" ", 1)[1])
            else:
                print(line, end="", file=sys.stderr)
        if child.wait() or "gui" not in report or "idle" not in report:
            raise RuntimeError("incomplete GUI benchmark")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
