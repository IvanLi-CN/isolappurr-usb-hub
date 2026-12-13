import importlib.util
import pathlib
import sys
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT = ROOT / ".github" / "scripts" / "manual_release.py"

spec = importlib.util.spec_from_file_location("manual_release", SCRIPT)
assert spec and spec.loader
manual_release = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = manual_release
spec.loader.exec_module(manual_release)


def release(tag, *, draft=False, prerelease=False):
    return {"tag_name": tag, "draft": draft, "prerelease": prerelease}


BASELINE = [release("v0.12.6"), release("v0.12.5"), release("v0.12.7-dev.1", prerelease=True)]


class ManualReleaseTest(unittest.TestCase):
    def test_symbolic_targets_bump_the_trusted_baseline(self) -> None:
        for target, expected in (("patch", "v0.12.7"), ("minor", "v0.13.0"), ("major", "v1.0.0")):
            result = manual_release.resolve(target, BASELINE)
            self.assertEqual(result["tag"], expected)
            self.assertFalse(result["isPrerelease"])
            self.assertEqual(result["channel"], "stable")
            self.assertEqual(result["baseline"], "v0.12.6")

    def test_prereleases_and_drafts_never_become_the_baseline(self) -> None:
        releases = [
            release("v0.12.6"),
            release("v0.12.7-dev.1", prerelease=True),
            release("v0.12.8-dev.1", prerelease=True),
            release("v0.13.0", draft=True),
        ]
        self.assertEqual(manual_release.resolve("patch", releases)["tag"], "v0.12.7")

    def test_explicit_prerelease_is_accepted_from_the_same_field(self) -> None:
        result = manual_release.resolve("0.13.0-dev.1", BASELINE)
        self.assertEqual(result["tag"], "v0.13.0-dev.1")
        self.assertTrue(result["isPrerelease"])
        self.assertEqual(result["channel"], "dev")

    def test_v_prefix_and_build_metadata(self) -> None:
        self.assertEqual(manual_release.resolve("v0.13.0", BASELINE)["tag"], "v0.13.0")
        with self.assertRaises(ValueError):
            manual_release.resolve("0.13.0+build.5", BASELINE)

    def test_target_must_exceed_the_baseline(self) -> None:
        for target in ("0.12.6", "0.12.5", "0.12.0-dev.1"):
            with self.assertRaises(ValueError):
                manual_release.resolve(target, BASELINE)

    def test_occupied_versions_are_refused(self) -> None:
        with self.assertRaises(ValueError):
            manual_release.resolve("0.12.7-dev.1", BASELINE)

    def test_symbolic_target_without_a_baseline_fails_closed(self) -> None:
        with self.assertRaises(ValueError):
            manual_release.resolve("patch", [])

    def test_first_release_requires_an_explicit_version(self) -> None:
        self.assertEqual(manual_release.resolve("0.1.0", [])["tag"], "v0.1.0")

    def test_same_source_retry_is_idempotent(self) -> None:
        releases = [release("v0.12.6"), release("v0.12.7")]
        result = manual_release.resolve(
            "0.12.7",
            releases,
            source_sha="abc123",
            tag_shas={"v0.12.7": "abc123"},
        )
        self.assertTrue(result["released"])
        self.assertEqual(result["tag"], "v0.12.7")

    def test_retry_from_a_different_source_is_a_conflict(self) -> None:
        releases = [release("v0.12.6"), release("v0.12.7")]
        with self.assertRaises(ValueError):
            manual_release.resolve(
                "0.12.7",
                releases,
                source_sha="def456",
                tag_shas={"v0.12.7": "abc123"},
            )

    def test_a_draft_is_never_reported_as_released(self) -> None:
        releases = [release("v0.12.6"), release("v0.12.7", draft=True)]
        with self.assertRaises(ValueError):
            manual_release.resolve(
                "0.12.7",
                releases,
                source_sha="abc123",
                tag_shas={"v0.12.7": "abc123"},
            )


    def test_unsupported_targets_are_rejected(self) -> None:
        for target in ("", "minor2", "latest", "0.13", "0.13.0.1"):
            with self.assertRaises(ValueError):
                manual_release.resolve(target, BASELINE)


if __name__ == "__main__":
    unittest.main()
