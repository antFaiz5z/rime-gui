#!/bin/sh
# 使用普通用户、一次性 HOME、独立 D-Bus 和 Xvfb 运行 Linux 实机验证。
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
project=$(CDPATH= cd -- "$script_dir/../.." && pwd)
cd "$project"

if [ "${1:-}" != __worker ]; then
    frontend=${1:-}
    case "$frontend" in ibus|fcitx5|install-check|layout|native-input|concurrency) ;; *) echo '用法：sh docs/validation/run-linux-sessions.sh ibus|fcitx5|install-check|layout|native-input|concurrency' >&2; exit 2 ;; esac
    [ "$(uname -s)" = Linux ] && [ "$(id -u)" != 0 ] || { echo '需要 Linux 普通账号' >&2; exit 2; }
    for program in dbus-run-session xvfb-run xauth cargo python3 timeout; do
        command -v "$program" >/dev/null || { echo "缺少 $program" >&2; exit 2; }
    done
    # 工具链位置在更换 HOME 前确定，不复制任何登录或应用配置。
    export RUSTUP_HOME=${RUSTUP_HOME:-"$HOME/.rustup"}
    export CARGO_HOME=${CARGO_HOME:-"$HOME/.cargo"}
    export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
    evidence=${RIME_GUI_LINUX_EVIDENCE_DIR:-"$project/work/linux-validation/$frontend"}
    mkdir -p "$evidence"
    evidence=$(CDPATH= cd -- "$evidence" && pwd)
    export RIME_GUI_LINUX_EVIDENCE_DIR=$evidence
    # 构建留在原账号工具环境中；一次性 HOME 只用于运行已固定的测试程序，
    # 避免构建脚本因每次 HOME/XDG 变化而重复构建，也不占用会话验收时限。
    case "$frontend" in
        ibus) package=rime-gui-core; test_name=linux_ibus_session ;;
        fcitx5) package=rime-gui-core; test_name=linux_fcitx_session ;;
        install-check) package=rime-gui-core; test_name=linux_install_lifecycle ;;
        layout) package=rime-gui; test_name=native_layout ;;
        native-input) package=rime-gui; test_name=linux_native_input ;;
        concurrency) package=rime-gui-core; test_name=linux_deployment_concurrency ;;
    esac
    if ! cargo test -p "$package" --test "$test_name" --locked --offline --no-run \
        --message-format=json > "$evidence/build.jsonl" 2> "$evidence/build.log"; then
        tail -35 "$evidence/build.log" >&2
        exit 1
    fi
    RIME_GUI_LINUX_TEST_EXECUTABLE=$(python3 -c '
import json, pathlib, sys
items = [json.loads(line) for line in pathlib.Path(sys.argv[1]).read_text().splitlines()]
paths = [item["executable"] for item in items if item.get("reason") == "compiler-artifact"
         and item.get("target", {}).get("name") == sys.argv[2] and item.get("executable")]
assert len(paths) == 1, "需要唯一测试程序"
path = pathlib.Path(paths[0]).resolve(strict=True)
assert path.is_file(), "测试程序不可访问"
print(path)
' "$evidence/build.jsonl" "$test_name")
    export RIME_GUI_LINUX_TEST_EXECUTABLE
    root=$(mktemp -d /tmp/rime-gui-linux.XXXXXXXX)
    # 只删除本进程 mktemp 创建的目录，不清理共享缓存或其它会话。
    trap 'rm -rf -- "$root"' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    trap 'exit 129' HUP
    export RIME_GUI_LINUX_TEST_ROOT=$root
    export HOME="$root/home" XDG_CONFIG_HOME="$root/home/.config"
    export XDG_DATA_HOME="$root/data" XDG_STATE_HOME="$root/state"
    export XDG_CACHE_HOME="$root/cache" XDG_RUNTIME_DIR="$root/runtime" TMPDIR="$root/tmp"
    mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" \
        "$XDG_CACHE_HOME" "$XDG_RUNTIME_DIR" "$TMPDIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    printf 'isolated-linux-session\n' > "$root/.rime-gui-linux-test-root"
    export XDG_DATA_DIRS=/usr/local/share:/usr/share XDG_CONFIG_DIRS=/etc/xdg LANG=C.UTF-8
    unset IBUS_ADDRESS DISPLAY XAUTHORITY SESSION_MANAGER WAYLAND_DISPLAY
    unset FCITX_DATA_HOME FCITX_CONFIG_HOME FCITX_CACHE_HOME FCITX_RUNTIME_DIR \
        FCITX_ADDON_DIRS FCITX_CONFIG_DIRS FCITX_DATA_DIRS FCITX_MODULE_PATH \
        SKIP_FCITX_PATH SKIP_FCITX_USER_PATH
    if timeout --kill-after=5s 300s dbus-run-session -- xvfb-run -a -s '-screen 0 1600x1100x24 -nolisten tcp' \
        sh "$script_dir/run-linux-sessions.sh" __worker "$frontend" > "$evidence/$frontend.log" 2>&1; then
        tail -35 "$evidence/$frontend.log"
    else
        result=$?
        tail -70 "$evidence/$frontend.log" >&2
        exit "$result"
    fi
    exit 0
fi

frontend=$2
# 内部入口同样验证隔离标记，不能用 __worker 绕过 HOME 与普通账户检查。
case "$frontend" in ibus|fcitx5|install-check|layout|native-input|concurrency) ;; *) exit 2 ;; esac
python3 -c 'import runpy, sys; runpy.run_path(sys.argv[1])["isolated_root"]()' "$script_dir/linux-input-driver.py"
evidence=$RIME_GUI_LINUX_EVIDENCE_DIR
daemon_pid=
stop_daemon() {
    if [ -n "$daemon_pid" ]; then
        kill "$daemon_pid" 2>/dev/null || true
        for attempt in 1 2 3 4 5 6 7 8 9 10; do
            if ! kill -0 "$daemon_pid" 2>/dev/null; then break; fi
            sleep 0.1
        done
        kill -KILL "$daemon_pid" 2>/dev/null || true
        wait "$daemon_pid" 2>/dev/null || true
    fi
    if [ -f "$RIME_GUI_LINUX_TEST_ROOT/fcitx5-daemon.log" ]; then
        cp "$RIME_GUI_LINUX_TEST_ROOT/fcitx5-daemon.log" "$evidence/fcitx5-daemon.log"
    fi
    if [ -f "$RIME_GUI_LINUX_TEST_ROOT/native-input.ppm" ]; then
        cp "$RIME_GUI_LINUX_TEST_ROOT/native-input.ppm" "$evidence/native-input.ppm"
    fi
    if [ -f "$HOME/.config/ibus/rime/build/ibus_rime.yaml" ]; then
        cp "$HOME/.config/ibus/rime/build/ibus_rime.yaml" "$evidence/ibus-latest.yaml"
    fi
}
trap stop_daemon EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

prepare_data() {
    mkdir -p "$1"
    printf 'patch:\n  schema_list:\n    - schema: luna_pinyin\n  menu/page_size: 5\n' > "$1/default.custom.yaml"
}

case "$frontend" in
ibus|native-input)
    prepare_data "$HOME/.config/ibus/rime"
    ibus-daemon --single --panel=disable --config=disable --xim > "$evidence/ibus-daemon.log" 2>&1 &
    daemon_pid=$!
    export RIME_GUI_LINUX_IBUS_DRIVER="$script_dir/linux-input-driver.py"
    # 等待隔离 IBus 总线可用，避免把服务初始化中的失败计为业务失败。
    ready=0
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if ibus list-engine >/dev/null 2>&1; then ready=1; break; fi
        sleep 0.3
    done
    [ "$ready" = 1 ] || { echo 'IBus 未启动' >&2; exit 1; }
    python3 "$RIME_GUI_LINUX_IBUS_DRIVER" --expected true --deploy --bootstrap
    if [ "$frontend" = ibus ]; then
        RIME_GUI_LINUX_IBUS_TEST=1 "$RIME_GUI_LINUX_TEST_EXECUTABLE" --ignored --nocapture --test-threads=1
    else
        export XMODIFIERS=@im=ibus GTK_IM_MODULE=ibus SLINT_BACKEND=winit-software
        export RIME_GUI_LINUX_INPUT_EVIDENCE="$RIME_GUI_LINUX_TEST_ROOT/native-input.ppm"
        M5_VALIDATE_LINUX_INPUT=1 timeout --kill-after=3s 25s \
            "$RIME_GUI_LINUX_TEST_EXECUTABLE"
    fi
    ;;
concurrency)
    export RIME_GUI_TEST_DEPLOYER=/usr/bin/rime_deployer
    export RIME_GUI_TEST_ENGINE_VERSION=1.13.1
    RIME_GUI_LINUX_CONCURRENCY_TEST=1 "$RIME_GUI_LINUX_TEST_EXECUTABLE" --ignored --nocapture
    ;;
install-check)
    RIME_GUI_LINUX_INSTALL_TEST=1 "$RIME_GUI_LINUX_TEST_EXECUTABLE" --nocapture
    ;;
fcitx5)
    prepare_data "$XDG_DATA_HOME/fcitx5/rime"
    mkdir -p "$XDG_CONFIG_HOME/fcitx5"
    cat > "$XDG_CONFIG_HOME/fcitx5/profile" <<'PROFILE'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=rime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=rime
Layout=

[GroupOrder]
0=Default
PROFILE
    export RIME_GUI_LINUX_FCITX_LOG="$RIME_GUI_LINUX_TEST_ROOT/fcitx5-daemon.log"
    export GLOG_logtostderr=1
    fcitx5 --keep --verbose 'rime=5' > "$RIME_GUI_LINUX_FCITX_LOG" 2>&1 &
    daemon_pid=$!
    gdbus wait --session org.fcitx.Fcitx5 --timeout 20
    fcitx5-remote -s rime
    gdbus introspect --session --dest org.fcitx.Fcitx5 --object-path /controller > "$evidence/fcitx5-controller.txt"
    ready=0
    for attempt in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
        if [ -s "$XDG_DATA_HOME/fcitx5/rime/build/default.yaml" ]; then ready=1; break; fi
        sleep 0.5
    done
    [ "$ready" = 1 ] || { echo 'Fcitx5 尚未生成初始编译产物' >&2; exit 1; }
    RIME_GUI_LINUX_FCITX_TEST=1 "$RIME_GUI_LINUX_TEST_EXECUTABLE" --ignored --exact \
        discovered_fcitx_session_binds_and_deploys_only_its_isolated_directory --nocapture
    DBUS_SESSION_BUS_ADDRESS="unix:path=$RIME_GUI_LINUX_TEST_ROOT/nonexistent-bus" \
        RIME_GUI_LINUX_FCITX_NO_BUS_TEST=1 "$RIME_GUI_LINUX_TEST_EXECUTABLE" --ignored --exact \
        missing_private_bus_rejects_deployment_without_changing_sources --nocapture
    ;;
layout)
    export SLINT_BACKEND=winit-software
    M2_LAYOUT_EVIDENCE="$evidence/layout" "$RIME_GUI_LINUX_TEST_EXECUTABLE"
    ;;
esac
