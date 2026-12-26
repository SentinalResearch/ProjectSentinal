"""Fusing the deterministic rules with the model: rules decide where they are exact, the model fills gaps."""

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))

from fusion import fuse  # noqa: E402


def call(function, **args):
    return {"name": function, "args": args}


def names(calls):
    return sorted(c["name"] for c in calls)


class FusionTest(unittest.TestCase):
    def test_test_counts_come_from_the_rules_and_skipped_from_the_model(self):
        # dev-real-pytest-pass: the model read "[100%]" as 100 passed; the rules read "3 passed".
        rules = [call("tests_summary", passed=3, failed=0, skipped=0)]
        model = [call("tests_summary", passed=100, failed=0, skipped=2)]
        self.assertEqual(fuse(rules, model), [call("tests_summary", passed=3, failed=0, skipped=2)])

    def test_a_metric_value_from_the_rules_wins_and_other_metrics_stay(self):
        rules = [call("metric_reported", name="loss", value=0.42)]
        model = [call("metric_reported", name="loss", value=4.2), call("metric_reported", name="accuracy", value=0.9)]
        fused = fuse(rules, model)
        self.assertIn(call("metric_reported", name="loss", value=0.42), fused)
        self.assertIn(call("metric_reported", name="accuracy", value=0.9), fused)
        self.assertEqual(len(fused), 2)

    def test_a_question_found_by_either_side_is_kept_once_preferring_the_rules(self):
        rules = [call("waiting_for_input", kind="confirm", prompt="Delete them? [y/N]")]
        model = [call("waiting_for_input", kind="text", prompt="Delete them?")]
        self.assertEqual(fuse(rules, model), rules)
        self.assertEqual(fuse([], model), model)

    def test_server_and_checkpoints(self):
        rules = [call("server_started", port=8000, url="http://0.0.0.0:8000"), call("checkpoint_created", path="a.pt")]
        model = [call("server_started", port=8000, url=None), call("checkpoint_created", path="a.pt"),
                 call("checkpoint_created", path="b.pt")]
        fused = fuse(rules, model)
        self.assertIn(call("server_started", port=8000, url="http://0.0.0.0:8000"), fused)
        self.assertEqual(sorted(c["args"]["path"] for c in fused if c["name"] == "checkpoint_created"), ["a.pt", "b.pt"])

    def test_progress_and_errors_come_from_the_model(self):
        # The rules' progress is often a loading bar, and their errors have no kind.
        rules = [call("progress_updated", current=4040, total=4040, unit="step"),
                 call("error_detected", kind="other", summary="Traceback")]
        model = [call("progress_updated", current=3, total=10, unit="epoch"), call("error_detected", kind="oom")]
        self.assertEqual(fuse(rules, model), model)

    def test_rules_progress_and_errors_never_stand_alone(self):
        # On dev they added 6 false progress and 15 false errors and nothing right:
        # loading bars and lines that merely contain "error".
        rules = [call("progress_updated", current=4040, total=4040, unit="step"),
                 call("error_detected", kind="other", summary="0 errors")]
        self.assertEqual(fuse(rules, []), [])

    def test_exact_rules_fill_in_when_the_model_says_nothing(self):
        rules = [call("metric_reported", name="loss", value=0.42), call("server_started", port=8000, url=None)]
        self.assertEqual(fuse(rules, []), rules)

    def test_warnings_keep_the_rules_summaries_and_the_larger_count(self):
        rules = [call("warning_detected", summary="DeprecationWarning: x")]
        model = [call("warning_detected"), call("warning_detected")]
        fused = [c for c in fuse(rules, model) if c["name"] == "warning_detected"]
        self.assertEqual(len(fused), 2)
        self.assertEqual(fused[0]["args"], {"summary": "DeprecationWarning: x"})

    def test_with_the_screen_a_mislabelled_metric_takes_the_printed_label(self):
        screen = "iter 60/100 | reward 17.11 | kl 0.0340 | entropy 0.800"
        model = [call("metric_reported", name="loss", value=17.11)]
        self.assertEqual(fuse([], model, screen), [call("metric_reported", name="reward", value=17.11)])

    def test_nothing_from_either_side_is_nothing(self):
        self.assertEqual(fuse([], []), [])


if __name__ == "__main__":
    unittest.main()
