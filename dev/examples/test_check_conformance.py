"""規則とフロントエンドの回帰資料が同じ入力を参照することを確かめる。"""

from argparse import Namespace
import unittest
from unittest.mock import patch

from check_conformance import check_rule, execute, inventory, select_paths


class ConformanceTest(unittest.TestCase):
    def test_legacy_inventory(self):
        cases, rules = inventory()
        self.assertEqual(len(cases), 479)
        self.assertTrue(all(case["goldens"] or case["path"] not in rules for case in cases))
        self.assertEqual({case["outcome"] for case in rules.values()}, {"accept", "warning", "reject"})

    def test_diagnostic_code_not_message_or_order(self):
        case = {"outcome": "reject", "code": "effects.purity.violated"}
        diagnostic = {"severity": "error", "code": case["code"], "message": "任意の表示"}
        other = {"severity": "error", "code": "effects.contract.stage_mismatch"}
        self.assertFalse(check_rule(case, 1, [other, diagnostic], {}))
        self.assertTrue(check_rule(case, 1, [other], {}))
        self.assertTrue(check_rule(case, 0, [diagnostic], {}))
        self.assertTrue(check_rule(case, 1, [{**diagnostic, "severity": "warning"}], {}))

    @patch("check_conformance.run_frontend", return_value=(0, []))
    def test_moved_source_requires_identical_bytes(self, _frontend):
        case = inventory()[0][0]
        old = {"status": 0, "codes": [], "sha": "0" * 64}
        _, _, errors = execute(Namespace(frontend="reml_frontend"), case["path"], None, case, {case["id"]: old})
        self.assertEqual(1, len(errors))
        self.assertIn("SHA-256", errors[0])

    def test_effects_subset_includes_old_ids(self):
        cases, rules = inventory()
        legacy = {row["path"]: row for row in cases}
        effects = set(select_paths("effects", legacy, rules))
        self.assertLess(effects, set(select_paths("control", legacy, rules)))
        self.assertEqual(effects & legacy.keys(), set(select_paths("effects", legacy, {})))
        self.assertEqual({"accept", "reject"}, {rules[p]["outcome"] for p in effects if p in rules})
        self.assertTrue(any("/matrix/" in p and p not in rules for p in effects))
        self.assertTrue(any("/core/effects/" in p for p in effects))
        self.assertTrue(all((rules.get(p) or legacy[p])["rule"] == "effects" for p in effects))

    def test_warning_is_not_a_rejection(self):
        case = {"outcome": "warning", "code": "migration.try_block.intermediate"}
        diagnostic = {"severity": "warning", "code": case["code"]}
        self.assertFalse(check_rule(case, 2, [diagnostic], {}))
        self.assertTrue(check_rule(case, 1, [diagnostic], {}))
        self.assertTrue(check_rule(case, 2, [], {}))

    def test_inferred_effects_must_be_complete(self):
        case = {"outcome": "accept", "effects": {"marked": ["io"]}}
        details = {"inference_complete": True, "inferred_effects": ["io"]}
        functions = {"marked": {"effect_details": details}}
        self.assertFalse(check_rule(case, 0, [], functions))
        self.assertTrue(check_rule(case, 0, [], {}))
        details["inference_complete"] = False
        self.assertTrue(check_rule(case, 0, [], functions))
        details.update(inference_complete=True, inferred_effects=[])
        self.assertTrue(check_rule(case, 0, [], functions))
