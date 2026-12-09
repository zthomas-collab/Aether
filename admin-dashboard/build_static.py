#!/usr/bin/env python3
"""Build the public aggregate audit report for Amplify Hosting."""

import json
from pathlib import Path
import shutil

from views import dashboard


def main():
    source = Path(__file__).resolve().parent
    output = source.parent / "dist"
    output.mkdir(exist_ok=True)
    report = source / "relay-benchmark.json"
    (output / "index.html").write_text(
        dashboard(json.loads(report.read_text(encoding="utf-8"))), encoding="utf-8"
    )
    for filename in ("style.css", "dashboard.js"):
        shutil.copyfile(source / filename, output / filename)
    shutil.copyfile(report, output / "benchmark.json")


if __name__ == "__main__":
    main()
