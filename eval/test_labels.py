"""The label printed before a value decides a metric's name when it is a known one."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from canon import printed_label, printed_unit, relabel_metrics, relabel_progress  # noqa: E402

RL = """iter 55/100 | reward 15.91 | kl 0.0320 | entropy 0.850
iter 60/100 | reward 17.11 | kl 0.0340 | entropy 0.800"""


def metric(name, value):
    return {"name": "metric_reported", "args": {"name": name, "value": value}}


class PrintedLabelTest(unittest.TestCase):
    def test_the_known_label_right_before_the_value(self):
        self.assertEqual(printed_label(RL, 17.11), ("reward", 1))
        self.assertEqual(printed_label(RL, 0.034), ("kl", 1))
        self.assertEqual(printed_label("Epoch 2: 20%| 40/200 [v_num=3, loss=2.02, lr=2e-04]", 0.0002)[0], "learning_rate")
        self.assertEqual(printed_label("{'loss': '0.2134', 'grad_norm': '2.1'}", 0.2134)[0], "loss")
        self.assertEqual(printed_label("第 1/5 轮  损失=1.989", 1.989)[0], "loss")

    def test_an_unknown_label_or_a_missing_value_says_so(self):
        self.assertEqual(printed_label("Verlust: 0.400", 0.4), ("", 0))
        self.assertEqual(printed_label("loss 1.0", 7.5), (None, -1))

    def test_a_label_is_a_whole_word(self):
        # "acc" must not be read out of "Genauigkeit_acc"-like run-ons inside another word
        self.assertEqual(printed_label("hacc 0.5", 0.5), ("", 0))


class RelabelTest(unittest.TestCase):
    def test_a_wrong_name_takes_the_printed_label(self):
        calls = [metric("loss", 17.11), metric("entropy", 0.034), metric("entropy", 0.8)]
        fixed = relabel_metrics(calls, RL)
        self.assertEqual(sorted((c["args"]["name"], c["args"]["value"]) for c in fixed),
                         [("entropy", 0.8), ("kl", 0.034), ("reward", 17.11)])

    def test_an_unknown_printed_label_keeps_the_model_name(self):
        # German "Verlust" is not in the vocabulary; the model read it right.
        calls = [metric("loss", 0.4)]
        self.assertEqual(relabel_metrics(calls, "Epoche 3/5 - Verlust: 0.400"), calls)

    def test_two_calls_for_one_name_keep_the_later_line(self):
        screen = "loss=1.2\nloss=1.1"
        fixed = relabel_metrics([metric("accuracy", 1.2), metric("loss", 1.1)], screen)
        self.assertEqual(fixed, [metric("loss", 1.1)])

    def test_other_calls_pass_through(self):
        calls = [{"name": "progress_updated", "args": {"current": 1, "total": 2, "unit": "epoch"}}]
        self.assertEqual(relabel_metrics(calls, "Epoch 1/2"), calls)


class ProgressUnitTest(unittest.TestCase):
    def test_the_unit_printed_next_to_the_count(self):
        self.assertEqual(printed_unit("第 1/5 轮  损失=1.989", 1, 5), "epoch")
        self.assertEqual(printed_unit("Epoch 3/10 loss 0.5", 3, 10), "epoch")
        self.assertEqual(printed_unit("iter 60/100 | reward 17.11", 60, 100), "step")
        self.assertEqual(printed_unit("Downloading 0.70G/2.71G", 0.7, 2.71), None)
        self.assertEqual(printed_unit("40/200 [00:30<00:37, 2.95it/s]", 40, 200), None)
        self.assertEqual(printed_unit("loss 1.0", 3, 10), None)
        # Lightning: "Epoch 1:" is not the unit of the bar's 20/100, which is two fields away
        self.assertEqual(printed_unit("Epoch 1: 20%|████▌     | 20/100 [00:30<00:37, 2.95it/s]", 20, 100), None)

    def test_a_unit_from_another_group_is_corrected_and_others_are_kept(self):
        calls = [{"name": "progress_updated", "args": {"current": 1, "total": 5, "unit": "step"}}]
        fixed = relabel_progress(calls, "第 1/5 轮  损失=1.989")
        self.assertEqual(fixed[0]["args"]["unit"], "epoch")
        same_group = [{"name": "progress_updated", "args": {"current": 60, "total": 100, "unit": "it"}}]
        self.assertEqual(relabel_progress(same_group, "iter 60/100"), same_group)
        unknown = [{"name": "progress_updated", "args": {"current": 2, "total": 5, "unit": "epoch"}}]
        self.assertEqual(relabel_progress(unknown, "Epoche 2/5 - Verlust: 0.6"), unknown)


if __name__ == "__main__":
    unittest.main()
