import importlib.util
import unittest
from pathlib import Path
from unittest.mock import patch

MODULE_PATH = Path(__file__).parents[1] / "mtkclient_adapter.py"
SPEC = importlib.util.spec_from_file_location("mtkclient_adapter", MODULE_PATH)
adapter = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(adapter)


class AdapterTests(unittest.TestCase):
    def test_doctor_is_strictly_read_only(self):
        with patch.object(adapter.importlib.metadata, "distribution") as distribution, patch.object(
            adapter.importlib.util, "find_spec", return_value=object()
        ):
            distribution.return_value.version = adapter.EXPECTED_VERSION
            result = adapter.inspect_installation()

        self.assertEqual(result["operation"], "doctor")
        self.assertTrue(result["version_matches"])
        self.assertEqual(result["missing_dependencies"], [])
        self.assertFalse(result["device_io_performed"])
        self.assertTrue(result["limitations"])

    def test_missing_distribution_is_reported(self):
        with patch.object(
            adapter.importlib.metadata,
            "distribution",
            side_effect=adapter.importlib.metadata.PackageNotFoundError,
        ), patch.object(adapter.importlib.util, "find_spec", return_value=None):
            result = adapter.inspect_installation()

        self.assertIsNone(result["installed_upstream_version"])
        self.assertFalse(result["version_matches"])
        self.assertEqual(len(result["missing_dependencies"]), len(adapter.DEPENDENCIES))

    def test_wrong_upstream_version_is_not_accepted(self):
        with patch.object(adapter.importlib.metadata, "distribution") as distribution, patch.object(
            adapter.importlib.util, "find_spec", return_value=object()
        ):
            distribution.return_value.version = "9.9.9"
            result = adapter.inspect_installation()

        self.assertFalse(result["version_matches"])


if __name__ == "__main__":
    unittest.main()
