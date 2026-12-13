#!/usr/bin/env python3
"""Resolve a manual release target against the trusted final baseline.

The release target is a single owner-supplied value: a symbolic bump
(`patch`, `minor`, `major`) or an explicit version (`X.Y.Z` or `X.Y.Z-pre`,
optionally `v`-prefixed). Nothing else selects the version: not PR labels,
not merge order, not a version file.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

SYMBOLIC_TARGETS = ("patch", "minor", "major")

VERSION_RE = re.compile(
    r"^v?(?P<major>0|[1-9]\d*)\.(?P<minor>0|[1-9]\d*)\.(?P<patch>0|[1-9]\d*)"
    r"(?:-(?P<pre>[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$"
)
BUILD_METADATA_RE = re.compile(r"^[0-9A-Za-z.-]+$")


def prerelease_key(pre: str) -> tuple[tuple[int, Any], ...]:
    """Return a comparable key for a SemVer prerelease string.

    Numeric identifiers compare numerically and sort before alphanumeric ones.
    """
    key: list[tuple[int, Any]] = []
    for identifier in pre.split("."):
        if identifier.isdigit():
            key.append((0, int(identifier)))
        else:
            key.append((1, identifier))
    return tuple(key)


@dataclass(frozen=True)
class Version:
    major: int
    minor: int
    patch: int
    pre: str | None = None

    def sort_key(self) -> tuple[int, int, int, int, tuple[tuple[int, Any], ...]]:
        # A final release sorts after any prerelease of the same core version.
        return (
            self.major,
            self.minor,
            self.patch,
            1 if self.pre is None else 0,
            prerelease_key(self.pre) if self.pre is not None else (),
        )

    def bump(self, release_type: str) -> "Version":
        if release_type == "major":
            return Version(self.major + 1, 0, 0)
        if release_type == "minor":
            return Version(self.major, self.minor + 1, 0)
        if release_type == "patch":
            return Version(self.major, self.minor, self.patch + 1)
        raise ValueError(f"unsupported release type: {release_type}")

    def tag(self) -> str:
        base = f"v{self.major}.{self.minor}.{self.patch}"
        return base if self.pre is None else f"{base}-{self.pre}"


def parse_version(raw: str) -> Version | None:
    if "+" in raw:
        return None
    match = VERSION_RE.match(raw.strip())
    if not match:
        return None
    return Version(
        int(match.group("major")),
        int(match.group("minor")),
        int(match.group("patch")),
        match.group("pre"),
    )


def load_releases(path: str) -> list[dict[str, Any]]:
    raw = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(raw, list):
        raise ValueError("releases JSON must be a list")
    return [item for item in raw if isinstance(item, dict)]


def trusted_final_baseline(releases: list[dict[str, Any]]) -> Version | None:
    """Highest published, non-draft, non-prerelease release with a final tag."""
    baseline: Version | None = None
    for release in releases:
        tag = release.get("tag_name")
        if not isinstance(tag, str):
            continue
        if release.get("draft") or release.get("prerelease"):
            continue
        version = parse_version(tag)
        if version is None or version.pre is not None:
            continue
        if baseline is None or version.sort_key() > baseline.sort_key():
            baseline = version
    return baseline


def occupied_versions(releases: list[dict[str, Any]]) -> dict[str, str]:
    """Every tag that parses as a version, mapped to its release state."""
    occupied: dict[str, str] = {}
    for release in releases:
        tag = release.get("tag_name")
        if not isinstance(tag, str):
            continue
        version = parse_version(tag)
        if version is None:
            continue
        state = "draft" if release.get("draft") else "published"
        occupied[version.tag()] = state
    return occupied


def load_tag_shas(path: str | None) -> dict[str, str]:
    """Map `refs/tags/<tag>` to the commit it points at."""
    if path is None:
        return {}
    raw = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(raw, list):
        raise ValueError("tags JSON must be a list")
    shas: dict[str, str] = {}
    for entry in raw:
        if not isinstance(entry, dict):
            continue
        ref = entry.get("ref")
        obj = entry.get("object") or {}
        if not isinstance(ref, str) or not ref.startswith("refs/tags/"):
            continue
        if obj.get("type") != "commit":
            continue
        sha = obj.get("sha")
        if isinstance(sha, str):
            shas[ref[len("refs/tags/"):]] = sha
    return shas


def resolve(
    target: str,
    releases: list[dict[str, Any]],
    *,
    source_sha: str | None = None,
    tag_shas: dict[str, str] | None = None,
) -> dict[str, Any]:
    cleaned = target.strip()
    if not cleaned:
        raise ValueError("target is required")

    baseline = trusted_final_baseline(releases)
    occupied = occupied_versions(releases)

    if cleaned in SYMBOLIC_TARGETS:
        if baseline is None:
            raise ValueError(
                "no trusted final baseline release exists; "
                "an explicit version is required for the first release"
            )
        version = baseline.bump(cleaned)
    else:
        version = parse_version(cleaned)
        if version is None:
            raise ValueError(
                f"unsupported target {target!r}: expected one of "
                f"{', '.join(SYMBOLIC_TARGETS)} or an explicit version"
            )

    tag = version.tag()
    released = False
    if tag in occupied:
        state = occupied[tag]
        tag_sha = (tag_shas or {}).get(tag)
        if state == "published" and source_sha and tag_sha == source_sha:
            # Same identity: the tag already points at this source, so the
            # retry is idempotent rather than a new release.
            released = True
        else:
            raise ValueError(
                f"version {tag} is already occupied by a {state} release; "
                "retry reuses that identity, it does not allocate a successor"
            )

    # An idempotent retry targets a version that already became the baseline,
    # so the monotonicity rule only applies to a new identity.
    if not released and baseline is not None:
        if version.sort_key() <= baseline.sort_key():
            raise ValueError(
                f"target {tag} must be greater than the trusted final baseline "
                f"{baseline.tag()}"
            )

    return {
        "target": cleaned,
        "version": tag[1:],
        "tag": tag,
        "isPrerelease": version.pre is not None,
        "channel": "dev" if version.pre is not None else "stable",
        "baseline": baseline.tag() if baseline is not None else None,
        "released": released,
    }


def write_github_output(path: str, values: dict[str, Any]) -> None:
    with open(path, "a", encoding="utf-8") as handle:
        for key, value in values.items():
            if value is None:
                continue
            rendered = "true" if value is True else "false" if value is False else value
            handle.write(f"{key}={rendered}\n")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    resolve_parser = sub.add_parser("resolve", help="resolve a release target")
    resolve_parser.add_argument("--target", required=True)
    resolve_parser.add_argument("--releases-json-file", required=True)
    resolve_parser.add_argument("--tags-json-file")
    resolve_parser.add_argument("--source-sha", required=True)
    resolve_parser.add_argument("--out", required=True)
    resolve_parser.add_argument("--github-output", required=True)

    args = parser.parse_args(argv)

    if args.command == "resolve":
        try:
            result = resolve(
                args.target,
                load_releases(args.releases_json_file),
                source_sha=args.source_sha,
                tag_shas=load_tag_shas(args.tags_json_file),
            )
        except ValueError as error:
            print(f"release target rejected: {error}", file=sys.stderr)
            return 1
        result["sourceSha"] = args.source_sha
        Path(args.out).write_text(
            json.dumps(result, indent=2) + "\n", encoding="utf-8"
        )
        write_github_output(args.github_output, result)
        print(json.dumps(result, sort_keys=True))
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
