#!/usr/bin/env python3
"""在显式隔离的 IBus 会话中验证菜单同路径部署和中文输入协议。"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import sys
import time


def isolated_root():
    root = Path(os.environ["RIME_GUI_LINUX_TEST_ROOT"])
    if not root.is_absolute() or root.is_symlink() or root.resolve() != root:
        raise RuntimeError("测试根目录必须是规范化的普通绝对目录")
    if os.geteuid() == 0:
        raise RuntimeError("输入法测试必须使用普通用户")
    marker = root / ".rime-gui-linux-test-root"
    if marker.read_text() != "isolated-linux-session\n":
        raise RuntimeError("缺少隔离测试标记")
    for name in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME",
                 "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "TMPDIR"):
        value = Path(os.environ[name]).resolve(strict=True)
        if not value.is_relative_to(root) or value == root:
            raise RuntimeError(f"{name} 不属于本次隔离目录")
    return root


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected", choices=("true", "false"), required=True)
    parser.add_argument("--deploy", action="store_true", required=True)
    parser.add_argument("--bootstrap", action="store_true", help="只准备初始会话，不作为本次重新部署完成证据")
    args = parser.parse_args()
    isolated_root()
    # 即使会话服务未响应，也不让单个验证进程无限等待。
    signal.alarm(27)
    import gi
    gi.require_version("IBus", "1.0")
    from gi.repository import GLib, IBus

    IBus.init()
    bus = IBus.Bus.new()
    if not bus.is_connected():
        raise RuntimeError("未连接隔离 IBus 总线")
    context = bus.create_input_context("rime-gui-isolated-validation")
    events = {"properties": [], "preedit": [], "auxiliary": [], "lookup": [], "commit": []}
    candidate = {"first": None}

    def properties(_context, values):
        index = 0
        while (value := values.get(index)) is not None:
            events["properties"].append(value.get_key())
            index += 1

    context.connect("register-properties", properties)
    context.connect("update-preedit-text", lambda _c, text, _cursor, visible:
                    events["preedit"].append((text.get_text(), bool(visible))))
    context.connect("update-auxiliary-text", lambda _c, text, visible:
                    events["auxiliary"].append((text.get_text(), bool(visible))))
    def lookup(_context, table, visible):
        count = table.get_number_of_candidates()
        events["lookup"].append((count, bool(visible)))
        candidate["first"] = table.get_candidate(0).get_text() if count and visible else None

    context.connect("update-lookup-table", lookup)
    context.connect("commit-text", lambda _c, text: events["commit"].append(text.get_text()))
    flags = IBus.Capabilite
    context.set_capabilities(int(flags.PREEDIT_TEXT | flags.AUXILIARY_TEXT |
                                 flags.LOOKUP_TABLE | flags.FOCUS | flags.PROPERTY))
    context.focus_in()
    # IBus 1.5.32 默认全局引擎模式会拒绝 Context.SetEngine；只切换本次私有总线。
    if bus.get_use_global_engine():
        if not bus.set_global_engine("rime"):
            raise RuntimeError("私有 IBus 总线拒绝切换至 Rime")
    else:
        context.set_engine("rime")
    deadline = time.monotonic() + 22

    def pump():
        main_context = GLib.MainContext.default()
        while main_context.pending():
            main_context.iteration(False)

    def wait_for(predicate, reason):
        while time.monotonic() < deadline:
            pump()
            if predicate():
                return
            time.sleep(0.01)
        raise RuntimeError(reason)

    try:
        wait_for(lambda: context.get_engine() is not None and
                 context.get_engine().get_name() == "rime" and "deploy" in events["properties"],
                 "未取得 Rime 引擎及真实 deploy 菜单属性")
    except RuntimeError as error:
        engine = context.get_engine()
        raise RuntimeError(f"{error}；engine={engine.get_name() if engine else None}, "
                           f"properties={events['properties']}") from error
    artifact = Path(os.environ["HOME"]) / ".config/ibus/rime/build/ibus_rime.yaml"
    before = artifact.read_bytes() if artifact.is_file() else None
    before_modified_ns = artifact.stat().st_mtime_ns if before is not None else 0
    # property_activate 没有完成返回值；继续等产物并验证实际输入信号。
    context.property_activate("deploy", 0)

    def expected_artifact():
        if not artifact.is_file() or artifact.is_symlink():
            return False
        import re
        current = artifact.read_bytes()
        values = re.findall(r"(?m)^  inline_preedit: (true|false)\s*$", current.decode())
        # Linux 文件时间可能略早于高精度请求时钟；以观察基线和内容差异核验，
        # 不把新文件归因于唯一触发器，也不允许旧同值产物充当恢复证据。
        fresh = current != before and artifact.stat().st_mtime_ns >= before_modified_ns
        return values == [args.expected] and (args.bootstrap or fresh)

    try:
        wait_for(expected_artifact, "菜单部署后未得到预期 IBus 编译值")
    except RuntimeError as error:
        current = artifact.read_bytes() if artifact.is_file() else b""
        raise RuntimeError(f"{error}；expected={args.expected}, changed={current != before}, "
                           f"mtime_ns={artifact.stat().st_mtime_ns if artifact.is_file() else None}, baseline_ns={before_modified_ns}, "
                           f"artifact={current.decode(errors='replace')}") from error
    # 产物可能早于词典维护完成。以完整拼音的首候选就绪作为输入条件，
    # 不能把维护期间丢掉部分按键后产生的另一个汉字误算为通过。
    while time.monotonic() < deadline:
        # IBus-Rime 的 Reset 不保证清空正在组合的拼音；使用引擎真实处理的 Escape。
        context.process_key_event(IBus.KEY_Escape, 0, 0)
        context.process_key_event(IBus.KEY_Escape, 0, int(IBus.ModifierType.RELEASE_MASK))
        pump()
        for name in ("preedit", "auxiliary", "lookup", "commit"):
            events[name].clear()
        candidate["first"] = None
        for key in "nihao":
            context.process_key_event(ord(key), 0, 0)
            context.process_key_event(ord(key), 0, int(IBus.ModifierType.RELEASE_MASK))
            pump()
            time.sleep(0.05)
        for _ in range(10):
            pump()
            time.sleep(0.01)
        if candidate["first"] == "你好":
            break
    else:
        raise RuntimeError(f"完整拼音的候选未就绪：first={candidate['first']!r}")
    inline = any(text and visible for text, visible in events["preedit"])
    auxiliary = any(text and visible for text, visible in events["auxiliary"])
    if inline != (args.expected == "true") or (args.expected == "false" and not auxiliary):
        raise RuntimeError(f"输入协议未加载预期预编辑配置：inline={inline}, auxiliary={auxiliary}")
    context.process_key_event(IBus.KEY_space, 0, 0)
    wait_for(lambda: "你好" in events["commit"], f"未收到完整拼音对应的‘你好’提交：{events}")
    result = {"ok": True, "engine": "rime", "inline_preedit": inline,
              "auxiliary": auxiliary, "lookup_received": True,
              "commit": events["commit"], "deploy_property": True,
              "deployment_evidence": "bootstrap-existing" if args.bootstrap else "fresh-artifact-and-input",
              "artifact_sha256": hashlib.sha256(artifact.read_bytes()).hexdigest()}
    context.focus_out()
    context.destroy()
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(f"IBus 隔离验证失败：{error}", file=sys.stderr)
        sys.exit(1)
