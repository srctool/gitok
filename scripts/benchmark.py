"""Run one Gitok Dev GUI benchmark. Redirect stdout to save the JSON report."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import datetime
import json
import math
import os
import platform
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import threading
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


def idle(pid, epoch_us=None):
    offset = time.time_ns() // 1000 - epoch_us if epoch_us is not None else None
    start = time.monotonic()
    cpu, rss = sample(pid)
    samples = [rss]
    intervals = []
    previous_time, previous_cpu = start, cpu
    for _ in range(3):
        time.sleep(2)
        end_cpu, rss = sample(pid)
        end = time.monotonic()
        seconds = end - previous_time
        if seconds <= 0 or end_cpu < previous_cpu:
            raise RuntimeError("invalid idle CPU sample")
        intervals.append(dict(seconds=round(seconds, 3),
                              cpu_percent=round(100 * (end_cpu - previous_cpu) / seconds, 3)))
        if offset is not None:
            intervals[-1].update(start_us=offset + round((previous_time - start) * 1e6),
                                 end_us=offset + round((end - start) * 1e6))
        previous_time, previous_cpu = end, end_cpu
        samples.append(rss)
    elapsed = end - start
    if elapsed >= 9:
        raise RuntimeError("idle sampling exceeded the idle window")
    return dict(seconds=round(elapsed, 3), cpu_percent=round(100 * (end_cpu - cpu) / elapsed, 3),
                intervals=intervals, rss_bytes=samples, median_mb=statistics.median(samples) / 1_000_000)


def correlate_idle(gui, measurements):
    """Join CPU intervals and UI events on the idle phase's monotonic timeline."""
    trace = gui.get("idle_events")
    if trace is None:
        return  # Reports from older binaries have no timing information.
    duration = trace["duration_us"]
    renders, changes = trace["render_us"], trace["activation_us"]
    if (len(renders) != gui["idle_draws_9s"] or type(trace["initially_active"]) is not bool
            or any(t < 0 or length < 0 or t + length > duration for t, length in renders)
            or any(t < 0 or t > duration or type(active) is not bool for t, active in changes)
            or any(a[0] > b[0] for a, b in zip(changes, changes[1:]))):
        raise ValueError("Invalid idle UI trace")
    previous = None
    for interval in measurements["intervals"]:
        left, right = interval["start_us"], interval["end_us"]
        if not 0 <= left < right <= duration or (previous is not None and left != previous):
            raise ValueError("CPU interval outside the idle trace or not contiguous")
        previous = right
        # Count starts once. Split a render spanning a boundary across both intervals.
        interval["renders"] = sum(left <= t < right for t, _ in renders)
        interval["render_us"] = sum(max(0, min(t + length, right) - max(t, left))
                                    for t, length in renders)
        interval["focus_changes"] = sum(left <= t < right for t, _ in changes)
        active = trace["initially_active"]
        active_us = 0
        cursor = left
        for t, state in changes:
            if t >= right:
                break
            if t > cursor:
                if active:
                    active_us += t - cursor
                cursor = t
            active = state
        interval["active_us"] = active_us + (right - cursor if active else 0)


STAGES = {
    "launch_to_window": "Peluncuran hingga pembuatan jendela",
    "window_to_probe": "Inisialisasi sebelum pemeriksaan Git",
    "git_probe": "Pemeriksaan Git",
    "project_read_and_install": "Pembacaan dan pemasangan proyek",
    "wait_for_idle": "Menunggu tes mendeteksi keadaan diam",
    "explicit_draw": "Render eksplisit",
}


LAUNCH_STAGES = {
    "launch_to_main": "Peluncuran hingga main",
    "prepare": "Persiapan sebelum GPUI",
    "gpui_run": "Pembuatan aplikasi hingga callback run",
    "kit_init": "Inisialisasi gpui-kit",
    "theme_and_shortcuts": "Tema dan pintasan",
    "open_window": "Opsi dan pembukaan jendela hingga callback",
}


WINDOW_STAGES = {
    "options": "Pembuatan opsi jendela",
    "open_to_callback": "Pembukaan jendela GPUI hingga callback",
}


def validate_breakdown(stages, labels, total):
    if (not isinstance(stages, dict) or stages.keys() != labels.keys()
            or any(type(value) is not int or value < 0 for value in stages.values())
            or sum(stages.values()) != total):
        raise ValueError("Durasi tahap startup tidak sesuai dengan total")


def validate_stages(gui):
    if "startup_stages_us" in gui:
        validate_breakdown(gui["startup_stages_us"], STAGES, gui["startup_us"])
    if "launch_stages_us" in gui:
        validate_breakdown(gui["launch_stages_us"], LAUNCH_STAGES,
                           gui["startup_stages_us"]["launch_to_window"])
    if "window_stages_us" in gui:
        validate_breakdown(gui["window_stages_us"], WINDOW_STAGES,
                           gui["launch_stages_us"]["open_window"])


def frame_stats(gui, pacing=False):
    """Summarize one GPUI run using the upper bound of each histogram bucket."""
    buckets = gui["fetch_intervals_ns"]

    def positive(value):
        return type(value) is int and value > 0

    if pacing:
        measurements = {}
        for key in ("callbacks", "redraw"):
            duration = gui[key]["duration_ns"]
            values = gui[key]["offsets_ns"]
            if (not positive(duration) or duration < 1_000_000_000 or not isinstance(values, list)
                    or not all(positive(v) and v <= duration for v in values)
                    or any(a >= b for a, b in zip(values, values[1:]))):
                raise ValueError("Sampel callback GPUI tidak valid")
            measurements[key] = len(values) * 1e9 / duration
    else:
        inputs = gui["palette_ns"]
        if not isinstance(inputs, list) or len(inputs) != 10 or not all(map(positive, inputs)):
            raise ValueError("Diperlukan sepuluh sampel latensi input GPUI")
        measurements = dict(median_ms=statistics.median(inputs) / 1e6, maximum_ms=max(inputs) / 1e6)
    if not isinstance(buckets, list) or not buckets:
        raise ValueError("Tidak ada interval presentasi GPUI")
    if not positive(gui["sample_ns"]) or (gui["refresh_ns"] is not None
                                         and not positive(gui["refresh_ns"])):
        raise ValueError("Durasi sampel atau interval layar tidak valid")
    previous = count = duration = 0
    for upper, frequency in buckets:
        if not positive(upper) or not positive(frequency) or upper <= previous:
            raise ValueError("Histogram interval presentasi GPUI tidak valid")
        previous = upper
        count += frequency
        duration += frequency * upper
    cumulative = 0
    for upper, frequency in buckets:
        cumulative += frequency
        if cumulative * 100 >= count * 95:
            p95 = upper
            break
    return dict(**measurements,
                sample_ms=gui["sample_ns"] / 1e6, intervals=count, coverage_ms=duration / 1e6, p95_ms=p95 / 1e6,
                fps=count * 1e9 / duration)


def summary(paths):
    """Compare like-for-like runs without treating render counts as display FPS."""
    runs = [json.loads(path.read_text(encoding="utf-8")) for path in paths]

    def config(run):
        metadata = {k: v for k, v in run.items() if k not in ("timestamp", "gui", "idle", "resources")}
        gui = run["gui"]
        if run.get("scenario") in ("frames", "pacing"):
            return (metadata, gui["version"], gui["viewport"], gui["refresh_ns"],
                    gui.get("power"), gui.get("thermal"))
        if "resources" in run:
            fixture = tuple(gui[k] for k in ("changes", "commits", "submodules"))
            return (metadata, gui["version"], gui["viewport"], fixture,
                    "workflow" in gui, "operations" in run["resources"])
        validate_stages(gui)
        stages = ("startup_stages_us" in gui, "launch_stages_us" in gui, "window_stages_us" in gui)
        conditions = None
        if "idle_events" in gui:
            trace = gui["idle_events"]
            conditions = (trace["power"], trace["thermal"])
            if any(not isinstance(pair, list) or len(pair) != 2
                   or not all(isinstance(value, str) and value for value in pair)
                   for pair in conditions):
                raise ValueError("Missing initial or final idle conditions")
            correlate_idle(gui, run["idle"])
        return (metadata, gui["version"], gui["viewport"], gui["fixture"], stages, conditions)

    first = runs[0]
    expected = config(first)
    for path, run in zip(paths[1:], runs[1:]):
        if config(run) != expected:
            raise ValueError(f"Konfigurasi {path} berbeda dari {paths[0]}")
    print(f"Gitok {first['gui']['version']} ({first['profile']}, {first['base'][:7]})"
          f" · {first['platform']} · {len(runs)} proses\n")

    def distribution(values, counts=False):
        numbers = [min(values), statistics.median(values), max(values)]
        if counts:
            return " | ".join(f"{value:g}".replace(".", ",") for value in numbers)
        return " | ".join(f"{value:.3f}".replace(".", ",") for value in numbers)

    def row(name, limit, values):
        values = list(values)
        counts = sum(value < limit for value in values)
        cells = distribution(values)
        print(f"| {name} | < {limit} | {cells} | {counts}/{len(values)} |")

    gui = [run["gui"] for run in runs]
    if first.get("scenario") in ("frames", "pacing"):
        pacing = first["scenario"] == "pacing"
        stats = [frame_stats(g, pacing) for g in gui]
        if "power" in gui[0]:
            print(f"Mode daya {gui[0]['power']}, kondisi termal {gui[0]['thermal']}")
        if gui[0]["refresh_ns"]:
            print(f"Refresh layar yang dilaporkan GPUI {1e9 / gui[0]['refresh_ns']:.2f} Hz\n")
        print("| Presentasi GPUI | Minimum | Median | Maksimum |")
        print("| --- | ---: | ---: | ---: |")
        if pacing:
            metrics = [("callbacks", "Callback tanpa refresh (Hz)"),
                       ("redraw", "Callback dengan refresh (Hz)")]
        else:
            metrics = [("median_ms", "Input palet median (ms)"),
                       ("maximum_ms", "Input palet maksimum (ms)")]
        for key, label in metrics + [("sample_ms", "Durasi sampel (ms)"),
                           ("intervals", "Interval animasi"),
                           ("coverage_ms", "Durasi interval (ms)"),
                           ("p95_ms", "Interval p95 (ms)"),
                           ("fps", "Presentasi selama animasi aktif (FPS)")]:
            values = [run[key] for run in stats]
            print(f"| {label} | {distribution(values, key == 'intervals')} |")
        return
    if "resources" in first:
        print("| Uji beban | Minimum | Median | Maksimum |")
        print("| --- | ---: | ---: | ---: |")

        def load_row(label, values, counts=False):
            print(f"| {label} | {distribution(list(values), counts)} |")

        for field, title in [("open_us", "Buka proyek"), ("rescan_us", "Pindai ulang"),
                             ("first_page_us", "Halaman awal History"),
                             ("history_us", "Seluruh History")]:
            load_row(f"{title} (ms)", (g[field] / 1000 for g in gui))
        for page in ("changes", "history"):
            samples = [sorted(g[page + "_scroll_us"]) for g in gui]
            load_row(f"Scroll {page.title()} median (ms)",
                     (statistics.median(s) / 1000 for s in samples))
            load_row(f"Scroll {page.title()} p95 (ms)",
                     (s[math.ceil(len(s) * .95) - 1] / 1000 for s in samples))
        phases = [("open", "buka"), ("rescan", "pindai ulang"),
                  ("interaction", "scroll dan riwayat")]
        if "workflow" in gui[0]:
            phases.append(("workflow", "alur submodule"))
            operations = [g["workflow"] for g in gui]
            load_row("Pindah repo median (ms)",
                     (statistics.median(op["switch_us"]) / 1000 for op in operations))
            for field, title in [("stage_us", "Stage"), ("commit_us", "Commit")]:
                load_row(f"{title} submodule (ms)", (op[field] / 1000 for op in operations))
        resources = [run["resources"] for run in runs]
        load_row("Puncak RSS Gitok (MB)", (r["peak_rss_bytes"] / 1_000_000 for r in resources))
        if "operations" in resources[0]:
            for key, label in (("read", "baca ulang"), ("stage", "stage"), ("commit", "commit")):
                load_row(f"Sesi Git saat {label}",
                         (r["operations"][key]["processes"] for r in resources), counts=True)
        for phase, name in phases:
            load_row(f"Proses Git saat {name}", (r[phase]["processes"] for r in resources), counts=True)
            load_row(f"Puncak Git aktif saat {name}", (r[phase]["peak_active"] for r in resources), counts=True)
        return

    if "idle_events" in gui[0]:
        trace = gui[0]["idle_events"]
        print(f"Mode daya {' → '.join(trace['power'])}, kondisi termal {' → '.join(trace['thermal'])}\n")
    print("| Metrik | Target | Minimum | Median | Maksimum | Di bawah ambang |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |")
    row("Startup (ms)", 1000, (g["startup_us"] / 1000 for g in gui))
    row("Render palet (ms)", 100, (statistics.median(g["palette_us"]) / 1000 for g in gui))
    print("| Animasi (FPS) | ≥ 60 | — | — | — | Belum terukur |")
    row("CPU diam (%)", 1, (run["idle"]["cpu_percent"] for run in runs))
    row("RAM diam (MB)", 150, (run["idle"]["median_mb"] for run in runs))
    row("Render repo (ms)", 100, (statistics.median(g["cached_switch_us"]) / 1000 for g in gui))
    if "idle_events" in gui[0]:
        print("\n| Proses | Interval | CPU (%) | Render | Durasi render (µs) | Perubahan fokus | Aktif (ms) |")
        print("| ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        for number, run in enumerate(runs, 1):
            for index, part in enumerate(run["idle"]["intervals"], 1):
                print(f"| {number} | {index} | {part['cpu_percent']:.3f} | {part['renders']} | "
                      f"{part['render_us']} | {part['focus_changes']} | {part['active_us'] / 1000:.3f} |"
                      .replace(".", ","))
    for field, labels, title in [
        ("startup_stages_us", STAGES, "Tahap startup"),
        ("launch_stages_us", LAUNCH_STAGES, "Rincian peluncuran hingga jendela"),
        ("window_stages_us", WINDOW_STAGES, "Rincian jendela"),
    ]:
        if field not in gui[0]:
            continue
        print(f"\n| {title} (ms) | Minimum | Median | Maksimum |")
        print("| --- | ---: | ---: | ---: |")
        for key, label in labels.items():
            times = [g[field][key] / 1000 for g in gui]
            cells = distribution(times)
            print(f"| {label} | {cells} |")


def standalone(binary, expected=None):
    samples = []
    for _ in range(6):
        start = time.perf_counter_ns()
        version = subprocess.check_output([binary, "--version"])
        samples.append((time.perf_counter_ns() - start) // 1000)
        line = version.decode().strip()
        if expected is None:
            expected = line
        if line != expected:
            raise RuntimeError("unexpected Gitok version")
    return samples, expected


def version_probe(command, first, executable):
    if first == "standalone":
        # Reject a stale build if Cargo replaces the binary after our samples.
        binary = executable.resolve(strict=True)
        samples, version = standalone(binary)
        before = output("git", "hash-object", binary)
    command.extend(["--release", "--", "run"])
    data = json.loads(subprocess.check_output(
        command, env=dict(os.environ, GITOK_BENCHMARK_VERSION=first), text=True))
    actual = data.pop("binary")
    if first == "standalone":
        if (not binary.samefile(actual) or version != data["version"]
                or before != output("git", "hash-object", actual)):
            raise RuntimeError("release binary changed or differs from Cargo build, repeat the probe")
    else:
        samples, _ = standalone(actual, data["version"])
    return dict(data, profile="release", standalone_us=samples, first=first,
                cache="OS caches retained", binary_blob=output("git", "hash-object", actual))


def compare_startup(command, binary, launch, fixed=False):
    if launch:
        order = ["first", "repeat"] * 4
        copy = "one Gitok copy for all pairs" if fixed else "fresh Gitok copy per pair"
        condition = f"{copy}, direct Git, no Gitok warmup"
    else:
        output(binary, "--version")
        order = ["direct", "fresh", "reused", "fresh", "reused", "direct"] * 2
        condition = "Gitok --version warmup"
    mode = "launch" if launch else "1"
    env = dict(os.environ, GITOK_BENCHMARK_GIT="fixed" if fixed else mode)
    lines = subprocess.check_output(command, text=True, env=env)
    runs = [json.loads(line.split(" ", 1)[1]) for line in lines.splitlines()
            if line.startswith("GITOK_RESULT ")]
    if [run["mode"] for run in runs] != order:
        raise RuntimeError("incomplete startup comparison or outdated flows executable")
    if len({(run["version"], run["git"]) for run in runs}) != 1:
        raise RuntimeError("Gitok or Git version changed during comparison")
    for run in runs:
        validate_stages(run)
    medians = {}
    for mode in dict.fromkeys(order):
        group = [run for run in runs if run["mode"] == mode]
        totals = [run["startup_us"] for run in group]
        stages = [run["startup_stages_us"] for run in group]
        medians[mode] = dict(startup=statistics.median(totals))
        if launch:
            medians[mode]["launch_to_main"] = statistics.median(
                run["launch_stages_us"]["launch_to_main"] for run in group)
        if "window_stages_us" in group[0]:
            for key in WINDOW_STAGES:
                medians[mode][key] = statistics.median(run["window_stages_us"][key] for run in group)
        for key in ("git_probe", "project_read_and_install"):
            medians[mode][key] = statistics.median(stage[key] for stage in stages)
    return dict(cache=f"shared fixture, fresh settings, {condition}, OS caches retained",
                binary_blob=output("git", "hash-object", binary), runs=runs, medians_us=medians)


def git_concurrency(lines):
    """Count overlapping Git Trace2 sessions, including short-lived children."""
    sessions = {}
    for line in lines:
        event = json.loads(line)
        kind = event["event"]
        if kind in ("start", "atexit"):
            sessions.setdefault(event["sid"], {})[kind] = event["time"]
    points = []
    for session in sessions.values():
        if len(session) != 2 or session["start"] >= session["atexit"]:
            raise RuntimeError("incomplete Git Trace2 session")
        points.extend([(session["start"], 1), (session["atexit"], -1)])
    active = peak = 0
    for _, change in sorted(points):
        active += change
        peak = max(peak, active)
    return dict(processes=len(sessions), peak_active=peak)


def sample_load(pid, stop):
    start = time.monotonic()
    samples = []
    while not stop.is_set():
        try:
            _, rss = sample(pid)
        except (FileNotFoundError, subprocess.CalledProcessError):
            break  # Gitok exited during the final sample.
        samples.append((round((time.monotonic() - start) * 1000), rss))
        stop.wait(0.05)
    if not samples:
        raise RuntimeError("no Gitok memory samples")
    return dict(columns=["elapsed_ms", "gitok_rss_bytes"], samples=samples,
                peak_rss_bytes=max(s[1] for s in samples))


def load_test(command, trace):
    stop = threading.Event()
    monitor = gui = None
    with ThreadPoolExecutor(max_workers=1) as pool, subprocess.Popen(
            command, env=dict(os.environ, GITOK_LOAD_TEST="1", GITOK_LOAD_TRACE=str(trace)),
            stdout=subprocess.PIPE, text=True) as child:
        try:
            for line in child.stdout:
                if line.startswith("GITOK_LOAD "):
                    monitor = pool.submit(sample_load, int(line.split()[1]), stop)
                elif line.startswith("GITOK_RESULT "):
                    stop.set()
                    gui = json.loads(line.split(" ", 1)[1])
                else:
                    print(line, end="", file=sys.stderr)
        finally:
            stop.set()
        if child.wait() or not gui or not monitor:
            raise RuntimeError("incomplete GUI load test")
        resources = monitor.result()
    if "workflow" not in gui:
        raise RuntimeError("missing submodule workflow")
    offsets = gui.pop("trace_offsets")
    resources.update(load_phases(trace, offsets))
    resources["operations"] = operation_phases(
        trace, gui["workflow"].pop("trace_offsets"), offsets[-2], offsets[-1])
    return dict(gui=gui, resources=resources,
                cache="fresh fixture and settings, warmed Gitok, OS caches retained")


def trace_phases(trace, offsets, phases, begin, end):
    """Read complete Trace2 sessions. A nameless interval belongs to the test harness."""
    if (len(offsets) != len(phases) + 1 or not all(type(o) is int for o in offsets)
            or offsets != sorted(offsets)
            or not 0 <= begin <= offsets[0] <= offsets[-1] <= end <= trace.stat().st_size):
        raise RuntimeError("invalid Git trace offsets")
    results = {}
    with trace.open("rb") as stream:
        for phase, start, stop in zip(phases, offsets, offsets[1:]):
            if phase is None:
                continue
            stream.seek(start)
            counts = git_concurrency(stream.read(stop - start).splitlines())
            if phase != "interaction" and not counts["processes"]:
                raise RuntimeError(f"no Git processes during {phase}")
            results[phase] = counts
    return results


def load_phases(trace, offsets):
    return trace_phases(trace, offsets, ("open", "rescan", "interaction", "workflow"),
                        0, trace.stat().st_size)


def operation_phases(trace, offsets, begin, end):
    return trace_phases(trace, offsets, ("read", "stage", None, "commit"), begin, end)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--release", action="store_true", help="use optimized Gitok Dev")
    mode.add_argument("--reuse-release", type=Path, metavar="FLOWS",
                      help="run a prebuilt release flows executable without invoking Cargo")
    mode.add_argument("--version-probe", action="store_true",
                      help="compare release --version launches inside and outside Cargo")
    mode.add_argument("--summary", nargs="+", type=Path, metavar="JSON",
                      help="summarize reports from the same configuration without running Gitok")
    comparison = parser.add_mutually_exclusive_group()
    comparison.add_argument("--compare-git", action="store_true",
                            help="compare startup with direct Git, fresh and reused wrappers")
    comparison.add_argument("--compare-launch", action="store_true",
                            help="compare first and repeat GUI launches with direct Git")
    parser.add_argument("--fixed-binary", action="store_true",
                        help="reuse one Gitok copy across all --compare-launch pairs")
    parser.add_argument("--first", choices=("direct", "fixture", "standalone"),
                        help="first launch condition for --version-probe (default: direct)")
    parser.add_argument("--binary", type=Path,
                        help="prebuilt release executable for --first standalone")
    frames = parser.add_mutually_exclusive_group()
    frames.add_argument("--pacing", action="store_true",
                        help="compare GPUI frame callbacks with and without explicit redraws")
    frames.add_argument("--frames", action="store_true",
                        help="measure GPUI input latency and animation presentation intervals")
    parser.add_argument("--load", action="store_true",
                        help="measure a large workspace, scrolling, RSS and concurrent Git processes")
    args = parser.parse_args()
    measure_frames = args.frames or args.pacing
    if measure_frames and (args.load or args.summary or args.version_probe or args.reuse_release):
        parser.error("--frames and --pacing can only be combined with --release")
    if args.load and (args.summary or args.version_probe or args.reuse_release):
        parser.error("--load only supports --release")
    if args.fixed_binary and not args.compare_launch:
        parser.error("--fixed-binary requires --compare-launch")
    comparing = args.compare_git or args.compare_launch
    if comparing and not args.reuse_release:
        parser.error("startup comparisons require --reuse-release FLOWS")
    if args.first and not args.version_probe:
        parser.error("--first requires --version-probe")
    if args.binary and args.first != "standalone":
        parser.error("--binary requires --first standalone")
    if args.reuse_release:
        args.reuse_release = args.reuse_release.resolve()
        if not args.reuse_release.is_file():
            parser.error("missing release flows executable")
    if args.binary:
        args.binary = args.binary.resolve()
    if args.summary:
        try:
            summary(args.summary)
        except (OSError, ValueError, KeyError, TypeError) as error:
            parser.error(str(error))
        return
    os.chdir(Path(__file__).resolve().parents[1])
    if args.version_probe:
        binary = args.binary or Path("target/release") / ("gitok.exe" if os.name == "nt" else "gitok")
        if args.first == "standalone" and not binary.is_file():
            parser.error("build Gitok Dev with cargo build --locked --release -p gitok-app first")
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
    if args.version_probe:
        report.update(version_probe(command, args.first or "direct", binary))
        print(json.dumps(report, indent=2))
        return
    if args.reuse_release:
        binary = Path("target/release") / ("gitok.exe" if os.name == "nt" else "gitok")
        if not binary.is_file():
            parser.error("missing target/release Gitok Dev executable")
        command = [args.reuse_release, "run", binary.resolve()]
        report.update(profile="release", launcher="prebuilt flows")
        if comparing:
            report.update(compare_startup(command, binary, args.compare_launch, args.fixed_binary))
            print(json.dumps(report, indent=2))
            return
    else:
        if args.release:
            command.append("--release")
        if measure_frames:
            command.extend(["--features", "frame-metrics"])
        command.extend(["--", "run"])
    if args.load:
        with tempfile.TemporaryDirectory() as folder:
            report.update(load_test(command, Path(folder).resolve() / "trace.json"))
        print(json.dumps(report, indent=2))
        return
    env = dict(os.environ, GITOK_BENCHMARK="1")
    if measure_frames:
        env["GITOK_FRAME_METRICS"] = "pacing" if args.pacing else "frames"
        report.update(scenario=env["GITOK_FRAME_METRICS"], cache="fresh settings and fixture, OS caches retained")
    with subprocess.Popen(command, env=env,
                          stdout=subprocess.PIPE, text=True) as child:
        for line in child.stdout:
            if line.startswith("GITOK_IDLE "):
                report["idle"] = idle(*map(int, line.split()[1:]))
            elif line.startswith("GITOK_RESULT "):
                report["gui"] = json.loads(line.split(" ", 1)[1])
            else:
                print(line, end="", file=sys.stderr)
        if child.wait() or "gui" not in report or (not measure_frames and "idle" not in report):
            raise RuntimeError("incomplete GUI benchmark")
    if args.reuse_release:
        report["binary_blob"] = output("git", "hash-object", binary)
    if measure_frames:
        frame_stats(report["gui"], args.pacing)
    else:
        validate_stages(report["gui"])
        correlate_idle(report["gui"], report["idle"])
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
