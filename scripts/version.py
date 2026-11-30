#!/usr/bin/env python3
"""Single-source SemVer versioning for GOST UI / Kover."""
from __future__ import annotations
import datetime
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SEMVER = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(\d+))?$")


def fail(message: str) -> "NoReturn":
    print(f"version: {message}", file=sys.stderr)
    raise SystemExit(1)


def read_version() -> str:
    path = ROOT / "VERSION"
    if not path.exists():
        fail("VERSION file is missing")
    value = path.read_text().strip()
    if not SEMVER.match(value):
        fail(f"invalid SemVer in VERSION: {value!r}")
    return value


def version_code(version: str) -> int:
    match = SEMVER.match(version)
    assert match
    major, minor, patch = (int(match.group(i)) for i in (1, 2, 3))
    stage = {"alpha": 1, "beta": 2, "rc": 3, None: 9}[match.group(4)]
    serial = int(match.group(5) or 0)
    code = major * 10_000_000 + minor * 100_000 + patch * 1_000 + stage * 100 + serial
    if code <= 0 or code > 2_100_000_000:
        fail(f"versionCode out of range: {code}")
    return code


def next_version(current: str, kind: str) -> str:
    match = SEMVER.match(current)
    assert match
    major, minor, patch = (int(match.group(i)) for i in (1, 2, 3))
    stage, serial = match.group(4), int(match.group(5) or 0)
    if kind == "prerelease":
        if stage is None:
            return f"{major}.{minor}.{patch}-alpha.1"
        return f"{major}.{minor}.{patch}-{stage}.{serial + 1}"
    if kind == "beta":
        # The stage transition itself: alpha.N -> beta.1, beta.N -> beta.N+1.
        # From rc or a stable release it is an error, not a silent downgrade -
        # the stage ladder only moves forward (version_code already orders
        # alpha=1 < beta=2 < rc=3 < stable=9).
        if stage == "beta":
            return f"{major}.{minor}.{patch}-beta.{serial + 1}"
        if stage == "alpha":
            return f"{major}.{minor}.{patch}-beta.1"
        fail(f"cannot bump {current!r} with 'beta': only alpha and beta qualify")
    if kind == "release":
        if stage is None:
            fail("already a stable release")
        return f"{major}.{minor}.{patch}"
    if stage is not None:
        fail("prerelease versions bump with 'prerelease' or 'release', not major/minor/patch")
    if kind == "major":
        return f"{major + 1}.0.0"
    if kind == "minor":
        return f"{major}.{minor + 1}.0"
    if kind == "patch":
        return f"{major}.{minor}.{patch + 1}"
    fail(f"unknown bump kind: {kind}")


def readme_version_line(text: str) -> str | None:
    match = re.search(r"Текущая версия: \*\*([^*]+)\*\*", text)
    return match.group(1) if match else None


def update_readme(version: str) -> None:
    """Keeps the version README advertises in step with VERSION.

    It drifted once already: `bump` touched VERSION, Cargo, the changelog and
    both mobile projects, but not the one file a reader sees first, so the
    repository announced alpha.2 while shipping alpha.3. The `check` below now
    fails on that drift instead of leaving it to whoever reads the front page.
    """
    path = ROOT / "README.md"
    if not path.exists():
        return
    text = path.read_text()
    if readme_version_line(text) is None:
        fail("README.md has no 'Текущая версия: **x**' line to update")
    text = re.sub(r"(Текущая версия: \*\*)[^*]+(\*\*)", rf"\g<1>{version}\g<2>", text, count=1)
    path.write_text(text)


def write_version(version: str) -> None:
    (ROOT / "VERSION").write_text(version + "\n")
    update_cargo(version)
    update_changelog(version)
    update_android(version)
    update_ios(version)
    update_readme(version)


def update_cargo(version: str) -> None:
    path = ROOT / "Cargo.toml"
    text = path.read_text()
    section = re.search(r"(?ms)^\[workspace\.package\]\s*(.*?)(?=^\[|\Z)", text)
    if not section:
        fail("Cargo.toml has no [workspace.package]")
    body = section.group(1)
    replaced, count = re.subn(r'(?m)^version\s*=\s*"[^"]+"', f'version = "{version}"', body, count=1)
    if count != 1:
        fail("Cargo.toml [workspace.package] has no version")
    text = text[:section.start(1)] + replaced + text[section.end(1):]
    path.write_text(text)


def update_changelog(version: str) -> None:
    path = ROOT / "CHANGELOG.md"
    text = path.read_text() if path.exists() else "# Changelog\n\n"
    if f"## [{version}]" in text:
        fail(f"CHANGELOG already has {version}")
    date = datetime.date.today().isoformat()
    entry = f"## [{version}] - {date}\n\n### Changed\n\n- Version bump.\n\n"
    marker = "## [Unreleased]\n\n"
    if marker in text:
        text = text.replace(marker, marker + entry, 1)
    else:
        text = text.rstrip() + "\n\n" + entry
    path.write_text(text)


def update_android(version: str) -> None:
    props = ROOT / "android/gameactivity/app/version.properties"
    if not (ROOT / "android/gameactivity").is_dir():
        return
    props.write_text(f"versionName={version}\nversionCode={version_code(version)}\n")


def update_ios(version: str) -> None:
    path = ROOT / "ios/project.yml"
    if not path.exists():
        return
    text = path.read_text()
    text = re.sub(r"(?m)^(\s*MARKETING_VERSION:\s*).*$", rf"\g<1>{version}", text)
    text = re.sub(r"(?m)^(\s*CURRENT_PROJECT_VERSION:\s*).*$", rf"\g<1>{version_code(version)}", text)
    path.write_text(text)


def changelog_has(version: str) -> bool:
    path = ROOT / "CHANGELOG.md"
    return path.exists() and f"## [{version}]" in path.read_text()


def check() -> None:
    version = read_version()
    cargo = (ROOT / "Cargo.toml").read_text()
    section = re.search(r"(?ms)^\[workspace\.package\]\s*(.*?)(?=^\[|\Z)", cargo)
    match = re.search(r'(?m)^version\s*=\s*"([^"]+)"', section.group(1) if section else "")
    if not match or match.group(1) != version:
        fail(f"Cargo.toml version != VERSION ({version})")
    if not changelog_has(version):
        fail(f"CHANGELOG has no entry for {version}")
    props = ROOT / "android/gameactivity/app/version.properties"
    if props.exists():
        values = dict(line.split("=", 1) for line in props.read_text().splitlines() if "=" in line)
        if values.get("versionName") != version or values.get("versionCode") != str(version_code(version)):
            fail("Android version.properties is out of sync")
    readme = ROOT / "README.md"
    if readme.exists():
        advertised = readme_version_line(readme.read_text())
        if advertised != version:
            fail(f"README.md advertises {advertised!r}, VERSION is {version}")
    ios = ROOT / "ios/project.yml"
    if ios.exists():
        text = ios.read_text()
        if f"MARKETING_VERSION: {version}" not in text:
            fail("iOS MARKETING_VERSION is out of sync")
        if f"CURRENT_PROJECT_VERSION: {version_code(version)}" not in text:
            fail("iOS CURRENT_PROJECT_VERSION is out of sync")
    print(f"version ok: {version} (code {version_code(version)})")


def tag() -> None:
    version = read_version()
    if subprocess.run(["git", "diff", "--quiet"], cwd=ROOT).returncode != 0:
        fail("working tree is dirty")
    if subprocess.run(["git", "diff", "--cached", "--quiet"], cwd=ROOT).returncode != 0:
        fail("index is dirty")
    tag = f"v{version}"
    if subprocess.run(["git", "rev-parse", "-q", "--verify", f"refs/tags/{tag}"], cwd=ROOT, capture_output=True).returncode == 0:
        fail(f"tag {tag} already exists")
    subprocess.run(["git", "tag", "-a", tag, "-m", f"Release {version}"], cwd=ROOT, check=True)
    print(f"tagged {tag}")


def main() -> None:
    args = sys.argv[1:]
    if not args:
        print("usage: version.sh show|check|tag|bump <prerelease|beta|release|major|minor|patch>")
        raise SystemExit(2)
    command = args[0]
    if command == "show":
        version = read_version()
        print(f"{version} (versionCode {version_code(version)})")
    elif command == "check":
        check()
    elif command == "tag":
        tag()
    elif command == "bump":
        if len(args) < 2:
            fail("usage: version.sh bump <kind> [message]")
        kind = args[1]
        message = args[2] if len(args) > 2 else "Version bump."
        current = read_version()
        new = next_version(current, kind)
        write_version(new)
        changelog = ROOT / "CHANGELOG.md"
        text = changelog.read_text()
        text = text.replace("- Version bump.", f"- {message}", 1)
        changelog.write_text(text)
        print(f"version {current} -> {new} (versionCode {version_code(new)})")
        print("next: git add -A && git commit -m 'chore(release): " + new + "' && scripts/version.sh tag")
    else:
        fail(f"unknown command: {command}")


if __name__ == "__main__":
    main()
