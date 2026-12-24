"""Run with python -B -m unittest discover -s scripts -p test_schema_lab.py."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock

from schema_lab import Publisher
from schema_lab_codegen import migration_code, module, table_from


def definition():
    return {"name": "camera_gear", "label": "Camera gear", "fields": [
        {"name": "name", "type": "text", "role": "title"},
        {"name": "detail", "type": "text", "role": "detail"},
        {"name": "count", "type": "u32", "role": "stock"},
        {"name": "calibrated", "type": "bool", "role": ""},
    ]}


class SchemaLabTest(unittest.TestCase):
    def test_only_structured_native_schema_is_accepted(self):
        raw = definition()
        source = module([table_from(raw, 100)])
        self.assertIn("#[table(accessor = studio_camera_gear)]", source)
        self.assertIn("pub field_count: u32", source)
        self.assertIn("pub field_calibrated: bool", source)
        self.assertIn("crate::lab::require_admin(ctx)?", source)
        for name in ('gear")', "gear/../studio", "Gear", "gear\n"):
            with self.assertRaises(ValueError):
                table_from({**raw, "name": name}, 100)
        raw["fields"][2]["type"] = "text"
        with self.assertRaises(ValueError):
            table_from(raw, 100)

    def test_review_is_not_publish_and_only_current_plan_can_apply(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            publisher = Publisher(root, root, 12001, 12002, Path("wasm-bindgen"))
            artifact = root / "compiled.wasm"
            artifact.write_bytes(b"compiled fixture")
            publisher.compile = Mock(return_value=artifact)
            publisher.publish = Mock()
            request = {"mode": "create", "table": definition()}
            first = publisher.review(request)
            second = publisher.review(request)
            self.assertNotEqual(first["plan"], second["plan"])
            self.assertEqual(publisher.tables, [])
            publisher.publish.assert_not_called()
            with self.assertRaises(ValueError):
                publisher.apply(first)
            publisher.discard(second)
            with self.assertRaises(ValueError):
                publisher.apply(second)
            third = publisher.review(request)
            artifact.write_bytes(b"different build")
            (root / "reviewed.wasm").write_bytes(b"replacement at the former review path")
            response = publisher.apply(third)
            self.assertEqual(response["name"], "camera_gear")
            reviewed, is_migration = publisher.publish.call_args.args
            self.assertEqual(reviewed.read_bytes(), b"compiled fixture")
            self.assertFalse(is_migration)
            with self.assertRaises(ValueError):
                publisher.apply(third)

    def test_migration_refuses_unrelated_drops_and_copies_each_field(self):
        table = table_from(definition(), 100)
        old = "mod migrate;\n#[spacetimedb::table(accessor = studio_camera_gear)]"
        with self.assertRaises(ValueError):
            migration_code(old + "\n#[spacetimedb::table(accessor = journal)]", table, "count")
        code = migration_code(old, table, "count")
        for fragment in ("id: row.id", "revision: row.revision", "field_name: row.field_name",
                         "field_detail: row.field_detail", "field_calibrated: row.field_calibrated",
                         "field_count: u64::from(row.field_count)", "old.count() != new.count()"):
            self.assertIn(fragment, code)
