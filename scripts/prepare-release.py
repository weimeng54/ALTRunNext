# Copyright (c) 2026 GPT-6.2 Sol
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

"""Prepare the public files from a successful Windows validation artifact."""

import hashlib
import os
import re
import shutil
import tomllib
from pathlib import Path
from zipfile import ZipFile


def main():
    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    tag = os.environ["RELEASE_TAG"]
    commit = os.environ["GITHUB_SHA"]
    repo = f'{os.environ["GITHUB_SERVER_URL"]}/{os.environ["GITHUB_REPOSITORY"]}'
    run = f'{repo}/actions/runs/{os.environ["GITHUB_RUN_ID"]}'
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag) or tag != f"v{version}":
        raise SystemExit(f"Expected the release tag v{version}")

    artifact = Path("artifact")
    if (artifact / "dist/COMMIT.txt").read_text(encoding="utf-8-sig").strip() != commit:
        raise SystemExit("The packages came from a different commit")
    changelog = Path("CHANGELOG.md").read_bytes()
    document = changelog.decode("utf-8").replace("\r\n", "\n")
    heading = re.search(rf"^## \[{re.escape(version)}\] - (\d{{4}}-\d{{2}}-\d{{2}})$", document, re.M)
    if not heading:
        raise SystemExit(f"Missing dated CHANGELOG.md section for {version}")
    notes = re.split(r"^## ", document[heading.end():], maxsplit=1, flags=re.M)[0].strip()
    if not notes:
        raise SystemExit(f"Empty CHANGELOG.md section for {version}")

    source = artifact / "target" / f"ALTRunNext-{commit[:8]}-Win11-x64"
    with ZipFile(source.with_suffix(".zip")) as portable:
        if portable.read("CHANGELOG.md").replace(b"\r\n", b"\n") != changelog.replace(b"\r\n", b"\n"):
            raise SystemExit("The portable package contains a different changelog")

    output = Path("release")
    output.mkdir()
    files = []
    for suffix, kind in (("-Setup.exe", "Windows 安装包 / Installer"), (".zip", "便携包 / Portable ZIP")):
        name = f"ALTRunNext-{version}-Win11-x64{suffix}"
        destination = output / name
        shutil.copyfile(source.with_name(source.name + suffix), destination)
        with destination.open("rb") as package:
            digest = hashlib.file_digest(package, "sha256").hexdigest()
        files.append(f"| `{name}` | {kind} | {destination.stat().st_size} | `{digest}` |")

    summary = [
        f"# ALTRunNext {tag} 发布摘要 / Release summary",
        "",
        f"- 发布日期 / Release date `{heading.group(1)}`",
        f"- 源码标签 / Source tag [`{tag}`]({repo}/tree/{tag})",
        f"- 源码提交 / Source commit [`{commit}`]({repo}/commit/{commit})",
        f"- 构建与验证 / Build and validation [GitHub Actions]({run})",
        f"- 版本说明 / Release notes [CHANGELOG.md]({repo}/blob/{tag}/CHANGELOG.md)",
        "",
        "## 交付文件 / Downloads",
        "",
        "| 文件 / File | 用途 / Type | 字节 / Bytes | SHA-256 |",
        "| --- | --- | ---: | --- |",
        *files,
        "",
        "## 验证结果 / Verification",
        "",
        "- Windows 构建、自动测试和原生界面回归通过。",
        "  Windows build, automated tests and native UI regressions passed.",
        "- 首次安装、覆盖升级、用户数据保留和卸载验证通过。",
        "  Fresh installation, upgrade, user data preservation and uninstall checks passed.",
        "",
    ]
    (output / "release-summary.md").write_text("\n".join(summary), encoding="utf-8", newline="\n")
    summary_url = f"{repo}/releases/download/{tag}/release-summary.md"
    notes += f"\n\n[发布摘要与 SHA-256 / Release summary and SHA-256]({summary_url})\n"
    (output / "release-notes.md").write_text(notes, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
