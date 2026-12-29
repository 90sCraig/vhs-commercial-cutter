import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import baseline
from scoring import aggregate, labels, score, selections


def rows(*selected):
    return [dict(start=a, end=b, keep=True) for a, b in selected] or [dict(start=0, end=1, keep=False)]


def graded(wanted, unwanted, selected, duration=100):
    return score(rows(*selected), *labels(wanted, unwanted, duration), duration)


class ScoreTests(unittest.TestCase):
    def test_complete_requires_continuity_and_known_edges(self):
        report = graded([[10, 20], [30, 40], [60, 70]], [[0, 10], [20, 30], [40, 50]],
                        [(9, 21), (27, 33), (34, 40), (60, 70)])
        pooled = aggregate([report])
        self.assertEqual(pooled['complete_breaks_recovered'], 1)
        self.assertEqual(pooled['start_boundary']['median_absolute_s'], 2)
        self.assertEqual(pooled['start_boundary']['max_absolute_s'], 3)

    def test_duration_events_boundaries_and_review(self):
        result = graded([[10, 30], [40, 50]], [[0, 10], [30, 40], [50, 100]],
                        [(8, 15), (17, 28), (60, 66)])
        self.assertEqual((result['tp_s'], result['fp_s'], result['fn_s']), (16, 8, 14))
        self.assertAlmostEqual(result['precision'], 16 / 24)
        self.assertAlmostEqual(result['recall'], 16 / 30)
        self.assertAlmostEqual(result['f1'], 32 / 54)
        self.assertEqual(result['missed_complete_breaks'], 1)
        self.assertEqual(result['false_break_spans'], [(60, 66)])
        self.assertEqual(result['internal_selection_gaps'], 1)
        self.assertEqual(result['start_boundary']['mean_signed_s'], -2)
        self.assertEqual(result['end_boundary']['mean_signed_s'], -2)
        self.assertEqual(result['manual_queue']['breaks_to_review'], 3)

    def test_partial_excludes_unknown_for_each_metric(self):
        result = graded([[10, 20], [80, 90]], [[0, 10], [28, 40], [50, 60]],
                        [(8, 31), (37, 45), (53, 57), (65, 70)])
        self.assertEqual((result['tp_s'], result['fp_s'], result['fn_s']), (10, 12, 10))
        self.assertEqual(result['selected_unknown_s'], 18)
        self.assertEqual(result['unknown_s'], 48)
        self.assertEqual(result['missed_complete_breaks'], 0)  # open-ended reference
        self.assertEqual(result['false_break_spans'], [(53, 57)])
        self.assertEqual(result['unclassified_predictions_without_wanted_overlap'], 2)
        self.assertEqual(result['start_boundary']['mean_signed_s'], -2)
        self.assertEqual(result['end_boundary']['count'], 0)

    def test_boundary_cannot_cross_unknown_even_if_true_edge_is_bounded(self):
        result = graded([[20, 30]], [[10, 20], [30, 40]], [(5, 38)])
        self.assertEqual(result['fully_bounded_wanted_breaks'], 1)
        self.assertIsNone(result['wanted_break_details'][0]['start_error_s'])
        self.assertEqual(result['wanted_break_details'][0]['end_error_s'], 8)

    def test_unknown_predictions_do_not_poison_undefined_metrics(self):
        result = graded([], [[0, 10]], [(95, 100)])
        self.assertEqual(result['selected_unknown_s'], 5)
        self.assertEqual(result['false_breaks'], 0)
        self.assertIsNone(result['precision'])
        self.assertIsNone(result['recall'])
        self.assertIsNone(result['f1'])
        missed = graded([[0, 5]], [[5, 100]], [])
        self.assertEqual(missed['missed_complete_breaks'], 1)
        self.assertIsNone(missed['precision'])
        self.assertEqual(missed['f1'], 0)

    def test_touching_rows_merge_for_score_but_keep_review_row_counts(self):
        selected = rows((0, 3), (3, 5), (6, 8))
        selected[0]['confirmed'] = True
        selected[2]['confirmed'] = True
        keep, queue = selections(selected, 10)
        self.assertEqual(keep, [(0, 5), (6, 8)])
        self.assertEqual(queue, dict(breaks=2, breaks_to_review=1, selected_rows=3,
                                     selected_rows_to_review=1))

    def test_pooled_counts_not_mean_ratios(self):
        a = graded([[0, 10]], [[10, 100]], [(0, 20)])
        b = graded([[0, 80]], [[80, 100]], [(0, 60)])
        total = aggregate([a, b])
        self.assertEqual((total['tp_s'], total['fp_s'], total['fn_s']), (70, 10, 20))
        self.assertAlmostEqual(total['precision'], 70 / 80)
        self.assertAlmostEqual(total['recall'], 70 / 90)
        self.assertAlmostEqual(total['f1'], 140 / 170)
        self.assertEqual(total['end_boundary']['mean_absolute_s'], 15)
        self.assertEqual(total['manual_queue']['breaks_to_review'], 2)

    def test_rejects_conflicts_bad_clocks_and_invalid_rows(self):
        for positive, negative in (([[0, 10]], [[5, 100]]), ([[True, 4]], []),
                                   ([[0, float('nan')]], []), ([[9, 10], [0, 5]], []),
                                   ([], [])):
            with self.subTest(positive=positive, negative=negative), self.assertRaises(ValueError):
                labels(positive, negative, 100)
        with self.assertRaisesRegex(ValueError, 'overlapping'):
            selections(rows((0, 2), (1, 3)), 10)


class RunnerTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='.smoke-tests-', dir=baseline.BENCHMARK)
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.manifest = self.root / 'manifest.json'

    def cohort(self):
        tapes = []
        for i in range(5):
            path = self.root / f'{i}.mp4'
            path.write_bytes(bytes([i]))  # unit-test bytes; not passed to the scanner
            tapes.append(dict(id=str(i), source=path.name, complete_capture=True,
                              duration_s=20, sha256=baseline.sha256(path),
                              wanted=[[5, 10]], unwanted=[[0, 5], [10, 20]]))
        return tapes

    def prep(self, entries, mode, expected_duration=20):
        self.manifest.write_text(json.dumps(dict(schema=1, tapes=entries)), encoding='utf-8')
        # Override location guard only for generated unit-test bytes in this worktree.
        original = baseline.REPO
        baseline.REPO = self.root / 'unrelated-repo'
        try:
            return baseline.prepare(self.manifest, mode, lambda _: expected_duration)
        finally:
            baseline.REPO = original

    def test_distinct_complete_cohort_and_partial_mode(self):
        entries = self.cohort()
        self.assertEqual(len(self.prep(entries, 'real')), 5)
        entries[0]['unwanted'].pop()
        with self.assertRaisesRegex(ValueError, 'incomplete annotations'):
            self.prep(entries, 'real')
        self.assertEqual(self.prep(entries, 'partial')[0].unknown, [(10, 20)])
        for mode in ('real', 'partial'):
            with self.assertRaisesRegex(ValueError, 'at least 5'):
                self.prep(entries[1:], mode)
        entries[0]['complete_capture'] = False
        with self.assertRaisesRegex(ValueError, 'whole original'):
            self.prep(entries, 'partial')

    def test_bad_duration_and_digest_and_duplicate_bytes_refused(self):
        entries = self.cohort()
        with self.assertRaisesRegex(ValueError, 'disagrees'):
            self.prep(entries, 'real', 19)
        (self.root / entries[1]['source']).write_bytes(bytes([0]))
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            self.prep(entries, 'real')
        entries[1]['sha256'] = entries[0]['sha256']
        with self.assertRaisesRegex(ValueError, 'duplicate source bytes'):
            self.prep(entries, 'real')
        entries[1]['source'] = entries[0]['source']
        with self.assertRaisesRegex(ValueError, 'distinct regular files'):
            self.prep(entries, 'real')

    def test_receipt_cold_and_warm_coverage(self):
        self.assertEqual(list(baseline.planned_windows(901)), [(0, 195), (45, 750), (645, 256)])
        receipt = dict(version=14, mode='cpu', source_id='0' * 16, duration_s=605, wall_s=1,
                       cached_windows=0, windows=[dict(from_s=0, length_s=605),
                                                  dict(from_s=525, length_s=80)],
                       segments=rows((0, 605)))
        self.assertEqual(baseline.validate_receipt(receipt, 605, False), 1)
        with self.assertRaisesRegex(ValueError, 'cache reuse'):
            baseline.validate_receipt(receipt, 605, True)
        receipt['cached_windows'] = 2
        self.assertEqual(baseline.validate_receipt(receipt, 605, True), 1)
        receipt['segments'] = rows((0, 200), (201, 605))
        with self.assertRaisesRegex(ValueError, 'segments do not span'):
            baseline.validate_receipt(receipt, 605, True)
        receipt['segments'] = rows((0, 605))
        receipt['windows'][1]['length_s'] = 78
        with self.assertRaisesRegex(ValueError, 'incomplete or shifted'):
            baseline.validate_receipt(receipt, 605, True)
        receipt['windows'].pop()
        with self.assertRaisesRegex(ValueError, 'missing expected'):
            baseline.validate_receipt(receipt, 605, True)

    def test_failed_child_exits_and_keeps_log(self):
        with self.assertRaisesRegex(ValueError, 'exit 3'):
            baseline.run_child([sys.executable, '-c', 'raise SystemExit(3)'], self.root, {}, 'cold')
        self.assertTrue((self.root / 'cold.log').exists())
        self.assertFalse((self.root / 'report.json').exists())

    def test_cli_refuses_real_data_paths_in_worktree(self):
        self.manifest.write_text('{}', encoding='utf-8')
        out = self.root / 'new'
        result = subprocess.run([sys.executable, '-B', str(baseline.BENCHMARK / 'baseline.py'),
                                 '--binary', sys.executable, '--manifest', str(self.manifest),
                                 '--output', str(out)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn('outside the repository', result.stderr)
        self.assertFalse(out.exists())


if __name__ == '__main__':
    unittest.main()
