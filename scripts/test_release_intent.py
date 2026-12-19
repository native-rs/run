"""Release intent must never be inferred from a routine commit."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from release_intent import validate_request


class ReleaseIntentTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.path = "docs/releases/v0.2.2.publish"
        (self.root / self.path).parent.mkdir(parents=True)
        (self.root / self.path).write_bytes(b"v0.2.2\n")
        (self.root / "docs/releases/v0.2.2.md").write_text("# Run 0.2.2\n\n- Fix updates.\n",
                                                              encoding="utf-8")

    def test_existing_marker_is_not_a_release_request(self):
        self.assertFalse(validate_request("0.2.2", [], self.root))

    def test_version_bump_without_marker_is_not_a_release_request(self):
        self.assertFalse(validate_request("0.2.3", [], self.root))

    def test_new_matching_marker_requests_release(self):
        self.assertTrue(validate_request("0.2.2", [("A", self.path)], self.root))

    def test_new_marker_for_wrong_version_is_rejected(self):
        with self.assertRaises(ValueError):
            validate_request("0.2.3", [("A", self.path)], self.root)

    def test_previous_marker_cannot_be_modified_or_removed(self):
        for operation in ("M", "D"):
            with self.subTest(operation=operation), self.assertRaises(ValueError):
                validate_request("0.2.2", [(operation, self.path)], self.root)

    def test_notes_are_required(self):
        (self.root / "docs/releases/v0.2.2.md").write_text("# Run 0.2.2\n", encoding="utf-8")
        with self.assertRaises(ValueError):
            validate_request("0.2.2", [("A", self.path)], self.root)

    def test_unknown_marker_contents_are_rejected(self):
        (self.root / self.path).write_bytes(b"v0.2.3\n")
        with self.assertRaises(ValueError):
            validate_request("0.2.2", [("A", self.path)], self.root)

    def test_prerelease_version_is_rejected(self):
        with self.assertRaises(ValueError):
            validate_request("0.2.2-beta", [("A", self.path)], self.root)


if __name__ == "__main__":
    unittest.main()
