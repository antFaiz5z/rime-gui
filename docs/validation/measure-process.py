"""只读采样已运行的隔离应用及其子进程；不启动、结束或修改被测应用。"""

import argparse
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import time


def cpu_seconds(value):
    """兼容 ps 的 [天-]时:分:秒和分:秒（秒可带小数）。"""
    days, separator, clock = value.partition("-")
    if not separator:
        clock, days = days, "0"
    parts = clock.split(":")
    if len(parts) not in (2, 3):
        raise ValueError("ps CPU 时间格式无效")
    seconds = float(parts[-1])
    minutes = int(parts[-2])
    hours = int(parts[0]) if len(parts) == 3 else 0
    if min(int(days), hours, minutes, seconds) < 0 or seconds >= 60:
        raise ValueError("ps CPU 时间范围无效")
    if len(parts) == 3 and minutes >= 60:
        raise ValueError("ps CPU 分钟范围无效")
    if not math.isfinite(seconds):
        raise ValueError("ps CPU 时间无效")
    return int(days) * 86400 + hours * 3600 + minutes * 60 + seconds


def parse_snapshot(text):
    rows = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 9:
            raise ValueError("ps 快照字段不完整")
        pid, parent, rss = map(int, fields[:3])
        if pid <= 0 or parent < 0 or rss < 0 or pid in rows:
            raise ValueError("ps 快照进程数据无效")
        rows[pid] = {"parent": parent, "rss_kib": rss,
                     "cpu_seconds": cpu_seconds(fields[3]),
                     "started": " ".join(fields[4:])}
    if not rows:
        raise ValueError("ps 快照为空")
    return rows


def read_snapshot():
    result = subprocess.run(
        ["ps", "-axo", "pid=,ppid=,rss=,time=,lstart="],
        capture_output=True, text=True, timeout=5,
        env={**os.environ, "LC_ALL": "C"}, check=True,
    )
    return parse_snapshot(result.stdout)


class Sampler:
    def __init__(self, pid):
        self.pid = pid
        self.root_identity = None
        self.known = set()
        self.previous = {}
        self.samples = []

    def record(self, rows, elapsed):
        root = rows.get(self.pid)
        if root is None:
            raise ValueError("根进程已退出或不可见")
        identity = (self.pid, root["started"])
        if self.root_identity is not None and identity != self.root_identity:
            raise ValueError("根进程 PID 已被复用")
        self.root_identity = identity
        selected = {self.pid}
        # 已观察的子进程即使被重新托管，也继续计入；身份变化不继承。
        selected.update(pid for pid, row in rows.items()
                        if (pid, row["started"]) in self.known)
        while True:
            children = {pid for pid, row in rows.items() if row["parent"] in selected}
            expanded = selected | children
            if expanded == selected:
                break
            selected = expanded
        current = {(pid, rows[pid]["started"]): rows[pid]["cpu_seconds"]
                   for pid in selected}
        delta = 0.0
        for key, value in current.items():
            if key in self.previous:
                increment = value - self.previous[key]
                if increment < 0:
                    raise ValueError("累计 CPU 时间倒退")
                delta += increment
        cpu = None
        if self.samples:
            interval = elapsed - self.samples[-1]["elapsed_seconds"]
            if interval <= 0:
                raise ValueError("采样时钟未递增")
            cpu = 100 * delta / interval
        self.known.update(current)
        self.previous = current
        self.samples.append({"elapsed_seconds": elapsed,
                             "rss_kib": sum(rows[pid]["rss_kib"] for pid in selected),
                             "cpu_percent_one_core": cpu, "process_count": len(selected)})

    def report(self, duration, interval, issues):
        rss = [s["rss_kib"] for s in self.samples]
        cpu = [s["cpu_percent_one_core"] for s in self.samples
               if s["cpu_percent_one_core"] is not None]
        elapsed = (self.samples[-1]["elapsed_seconds"] - self.samples[0]["elapsed_seconds"]
                   if len(self.samples) > 1 else 0.0)
        cpu_total = sum(
            (later["elapsed_seconds"] - earlier["elapsed_seconds"])
            * later["cpu_percent_one_core"] / 100
            for earlier, later in zip(self.samples, self.samples[1:])
        )
        issues = list(issues)
        if not cpu:
            issues.append("没有足够的快照计算 CPU 差分")
        return {
            "schema_version": 1, "platform": platform.system(),
            "root_pid": self.pid, "requested_duration_seconds": duration,
            "requested_interval_seconds": interval,
            "observed_duration_seconds": elapsed,
            "sampling_complete": not issues and bool(cpu),
            "issues": issues, "release_acceptance": "not_assessed",
            "summary": {
                "rss_peak_kib": max(rss) if rss else None,
                "rss_median_kib": statistics.median(rss) if rss else None,
                "cpu_time_total_seconds": cpu_total if cpu else None,
                "cpu_time_weighted_mean_percent_one_core": 100 * cpu_total / elapsed if cpu else None,
                "cpu_p95_percent_one_core": sorted(cpu)[math.ceil(len(cpu) * 0.95) - 1] if cpu else None,
                "cpu_peak_percent_one_core": max(cpu) if cpu else None,
                "cpu_median_percent_one_core": statistics.median(cpu) if cpu else None,
            },
            "unmeasured": ["GPU", "冷启动", "编辑与试编译峰值", "包体和安装体积"],
            "limitations": [
                "RSS 为进程树之和，共享页可能重复计入；不含系统文件缓存。",
                "ps CPU 时间精度因平台不同；短间隔数据须结合完整采样期分析。",
                "子进程首次出现和消失之间未观察到的 CPU 不计入；短命子进程可能完全遗漏。",
                "lstart 身份只有秒精度，同一秒内的 PID 复用不能可靠识别。",
                "不验证应用是否为 release 构建，也不验证窗口或输入法是否可用。",
            ],
            "samples": self.samples,
        }


def positive(value):
    number = float(value)
    if not math.isfinite(number) or number <= 0:
        raise argparse.ArgumentTypeError("必须是有限正数")
    return number


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--duration-seconds", type=positive, default=60)
    parser.add_argument("--interval-seconds", type=positive, default=0.5)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if platform.system() not in ("Darwin", "Linux"):
        parser.error("仅支持 macOS 和 Linux")
    if args.pid <= 0 or args.duration_seconds < args.interval_seconds:
        parser.error("PID 必须为正，时长必须不少于采样间隔")
    sampler, issues = Sampler(args.pid), []
    # 排他创建在采样前完成，避免耗时采样后覆盖已有证据。
    try:
        output = args.output.open("x", encoding="utf-8")
    except OSError:
        parser.error("无法创建报告，请使用不存在且可写的输出路径")
    with output:
        started = time.monotonic()
        while True:
            try:
                before = time.monotonic()
                rows = read_snapshot()
                elapsed = time.monotonic() - started
                if elapsed - (before - started) > args.interval_seconds * 2:
                    issues.append("快照获取耗时超过两个采样间隔")
                if sampler.samples and elapsed - sampler.samples[-1]["elapsed_seconds"] > args.interval_seconds * 2:
                    issues.append("存在超过两个采样间隔的缺口")
                sampler.record(rows, elapsed)
            except (ValueError, OSError, subprocess.SubprocessError):
                issues.append("快照失败、根进程退出、PID 复用或累计计数异常")
                break
            if elapsed >= args.duration_seconds:
                break
            time.sleep(min(args.interval_seconds, args.duration_seconds - elapsed))
        report = sampler.report(args.duration_seconds, args.interval_seconds, issues)
        json.dump(report, output, ensure_ascii=False, indent=2)
        output.write("\n")
    if not report["sampling_complete"]:
        print("采样不完整，报告不能作为通过证据。", file=sys.stderr)
        return 1
    print("采样完成；仅含进程指标，不代表发行验收通过。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
