"""核对设计交付与文档，使用 --write 在核验通过后更新静态报告。"""

import argparse
import csv
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import sys

DOCS = Path(__file__).resolve().parents[1]
REPORT = DOCS / "validation/design-docs-check.json"
HTML = DOCS / "design/index.html"


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def collect():
    errors = []
    markdown = [DOCS.parent / "README.md", DOCS.parent / "CONTRIBUTING.md",
                *sorted(DOCS.rglob("*.md"))]
    files = [*markdown, *sorted(DOCS.rglob("*.html"))]
    for path in markdown:
        text = path.read_text(encoding="utf-8")
        if len(re.findall(r"^\s*```", text, re.M)) % 2:
            errors.append(f"{path.name} 的代码围栏未配对")
        targets = re.findall(r"\]\(([^)\s]+)\)", text)
        targets.extend(re.findall(r"^\[[^]]+\]:\s*(\S+)", text, re.M))
        for url in targets:
            if "://" in url or url.startswith(("#", "mailto:")):
                continue
            if not (path.parent / url.split("#")[0]).exists():
                errors.append(f"{path.name} 本地链接失效 {url}")
        refs = set(re.findall(r"^\[([^]]+)\]:", text, re.M))
        for ref in re.findall(r"\]\[([^]\n]+)\]", text):
            if ref not in refs:
                errors.append(f"{path.name} 缺少引用 {ref}")

    counts, catalogs = {}, {}
    for path in sorted((DOCS / "catalogs").glob("*.csv")):
        files.append(path)
        with path.open(encoding="utf-8-sig", newline="") as stream:
            reader = csv.DictReader(stream)
            rows = list(reader)
            required = set(reader.fieldnames) - {"notes", "label"}
            counts[path.name] = {"rows": len(rows), "columns": len(reader.fieldnames)}
        if len({r["id"] for r in rows}) != len(rows):
            errors.append(f"{path.name} 目录 ID 重复")
        for n, row in enumerate(rows, 2):
            if None in row or any(not (row[k] or "").strip() for k in required):
                errors.append(f"{path.name} 第 {n} 行缺少必填值或列数异常")
            if not re.search(r"/[0-9a-f]{40}/.+#L\d+", row.get("source_url") or ""):
                errors.append(f"{path.name} 第 {n} 行未定位提交及行号")
        catalogs[path.stem] = rows

    html = HTML.read_text(encoding="utf-8")
    index = (DOCS / "README.md").read_text(encoding="utf-8")
    review = (DOCS / "design/design-review.md").read_text(encoding="utf-8").split("## 历史记录", 1)[0]
    version = re.search(r"<title>.*?交互设计稿 ([\d.]+)</title>", html)[1]
    for path in [DOCS / "README.md", DOCS / "design/README.md",
                 DOCS / "design/design-system.md", DOCS / "design/setting-editors.md"]:
        if f"v{version}" not in path.read_text(encoding="utf-8"):
            errors.append(f"{path.relative_to(DOCS.parent)} 未指向 v{version}")
    if sha256(HTML) not in review or f"v{version}" not in review:
        errors.append("最新评审记录与 HTML 的版本或摘要不符")

    def embedded(name):
        return json.JSONDecoder().raw_decode(html.split(f"const {name} = ", 1)[1].lstrip())[0]

    frontend = catalogs.get("frontend-settings", [])
    expected_frontends = {"Squirrel": 55, "Weasel": 81, "Fcitx5": 9, "IBus": 5}
    if dict(Counter(row["scope"] for row in frontend)) != expected_frontends:
        errors.append("前端记录数与平台基线不同")
    for row in frontend:
        label = row.get("label", "").strip()
        if not label or not re.search(r"[\u4e00-\u9fff]", label):
            errors.append(f"前端缺少结构化中文标题 {row['id']}")
    for scope in expected_frontends:
        labels = [row.get("label", "") for row in frontend if row["scope"] == scope]
        if len(labels) != len(set(labels)):
            errors.append(f"前端中文标题重复 {scope}")
    html_catalog = embedded("catalog")
    html_by_id = {row["id"]: row for row in html_catalog}
    inventory = catalogs.pop("settings-inventory")
    for row in inventory:
        if row.get("label") != html_by_id.get(row["id"], {}).get("label"):
            errors.append(f"HTML 与合并目录的中文标题不同 {row['id']}")

    if [(c["id"], c["path"]) for c in embedded("catalog")] != [(r["id"], r["path_template"]) for r in inventory]:
        errors.append("HTML 字段 ID、路径或顺序与合并目录不同")
    source = {(group, r["id"]): r for group, rows in catalogs.items() for r in rows}
    if len(source) != len(inventory):
        errors.append("来源与合并目录的记录总数不同")
    for row in inventory:
        original = source.get((row["source_catalog"], row["id"]))
        if not original or any(row[k] != v for k, v in original.items()):
            errors.append(f"合并目录与来源不符 {row['id']}")
    guide = (DOCS / "catalogs/value-guide.md").read_text(encoding="utf-8")
    options = embedded("valueGuides")
    for row in inventory:
        key = row["id"]
        if f" · {key}\n" not in guide and f" · {key} |" not in guide:
            errors.append(f"取值文档遗漏 {key}")
        if "enum" in row["value_type"] and not options.get(key):
            errors.append(f"枚举缺少选项 {key}")
    for key, values in options.items():
        for raw, label, hint in values:
            if f"| `{raw}` | {label} | {hint} |" not in guide:
                errors.append(f"HTML 与取值文档不符 {key} / {raw}")
    return {
        "date": re.search(r"核对日期：([\d-]+)", index)[1],
        "document_version": re.search(r"版本：([\d.]+)", index)[1],
        "design_version": version,
        "result": "failed" if errors else "passed",
        "scope": "静态核对文档与设计稿。浏览器实测和原生验证边界见设计评审记录。",
        "markdown_documents": len(markdown),
        "csv": counts,
        "option_tables": len(options),
        "option_rows": sum(map(len, options.values())),
        "checks": ["本地文件链接及引用", "代码围栏", "CSV ID、必填项与固定源码引用",
                   "分表、合并目录和 HTML 字段路径", "选项取值及含义", "前端中文标题、平台记录数与目录投影", "交付版本号与评审指纹"],
        "errors": errors,
        "sha256": {p.relative_to(DOCS.parent).as_posix(): sha256(p) for p in files},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="通过检查后重建报告")
    args = parser.parse_args()
    report = collect()
    if report["errors"]:
        sys.exit("\n".join(report["errors"]))
    if args.write:
        REPORT.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    elif not REPORT.exists() or report != json.loads(REPORT.read_text(encoding="utf-8")):
        sys.exit("静态报告已过期。核对业务说明与设计稿后，加 --write 更新。")
    print(f'通过 · HTML v{report["design_version"]} · {report["markdown_documents"]} 份 Markdown · {report["option_rows"]} 行选项')
