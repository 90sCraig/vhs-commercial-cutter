"""Capture-clock interval scoring for unedited Cutter Lab suggestions."""

from math import isfinite
from statistics import mean, median

# index.html: buildBreaks uses strict abs(end - start) < eps.
UI_EPS = 1e-6


def number(value, label):
    if type(value) not in (float, int) or not isfinite(value):
        raise ValueError(f"{label} must be a finite number")
    return float(value)


def spans(items, duration, label):
    """Validate ordered, disjoint half-open spans; coalesce touching ones."""
    if not isinstance(items, list):
        raise ValueError(f"{label} must be a list")
    result = []
    for item in items:
        if not isinstance(item, (list, tuple)) or len(item) != 2:
            raise ValueError(f"{label}: expected [start, end]")
        a, b = (number(t, label) for t in item)
        if not 0 <= a < b <= duration or (result and a < result[-1][1]):
            raise ValueError(f"{label}: unordered, overlapping or out-of-range intervals")
        if result and a == result[-1][1]:
            result[-1] = (result[-1][0], b)
        else:
            result.append((a, b))
    return result


def complement(intervals, duration):
    previous = 0.0
    for a, b in intervals:
        if previous < a:
            yield previous, a
        previous = b
    if previous < duration:
        yield previous, duration


def overlap(a, b):
    return max(0.0, min(a[1], b[1]) - max(a[0], b[0]))


def length(intervals):
    return sum(b - a for a, b in intervals)


def labels(wanted, unwanted, duration):
    positive = spans(wanted, duration, "wanted")
    negative = spans(unwanted, duration, "unwanted")
    known = spans(sorted(positive + negative), duration, "wanted/unwanted (conflicts)")
    if not known:
        raise ValueError("at least one wanted or unwanted span is required")
    return positive, negative, list(complement(known, duration))


def selections(rows, duration):
    if not isinstance(rows, list) or not rows:
        raise ValueError("missing nonempty segment list")
    keep, groups = [], []
    previous_end = 0.0
    previous_kept = False
    for row in rows:
        if not isinstance(row, dict) or type(row.get('keep')) is not bool:
            raise ValueError("segment requires boolean keep")
        a, b = (number(row.get(k), k) for k in ('start', 'end'))
        if not previous_end <= a < b <= duration:
            raise ValueError("segments unordered, overlapping or outside duration")
        if row['keep']:
            keep.append((a, b))
            if not previous_kept or abs(previous_end - a) >= UI_EPS:
                groups.append(0)
            groups[-1] += row.get('confirmed') is not True
        previous_end, previous_kept = b, row['keep']
    queue = {'breaks': len(groups), 'breaks_to_review': sum(n > 0 for n in groups),
             'selected_rows': len(keep), 'selected_rows_to_review': sum(groups)}
    return spans(keep, duration, 'selection'), queue


def ratios(tp, fp, fn):
    return {'precision': tp / (tp + fp) if tp + fp else None,
            'recall': tp / (tp + fn) if tp + fn else None,
            'f1': 2 * tp / (2 * tp + fp + fn) if 2 * tp + fp + fn else None}


def edges(errors):
    return {'count': len(errors), 'mean_signed_s': mean(errors) if errors else None,
            'mean_absolute_s': mean(map(abs, errors)) if errors else None,
            'median_absolute_s': median(map(abs, errors)) if errors else None,
            'max_absolute_s': max(map(abs, errors), default=None)}


SUM_FIELDS = ('tp_s', 'fp_s', 'fn_s', 'wanted_s', 'unwanted_s', 'unknown_s',
              'selected_s', 'selected_unknown_s', 'fully_bounded_wanted_breaks',
              'complete_breaks_recovered', 'missed_complete_breaks', 'false_breaks', 'internal_selection_gaps',
              'unclassified_predictions_without_wanted_overlap')


def score(rows, positive, negative, unknown, duration):
    predicted, queue = selections(rows, duration)
    details = []
    tp = fp = fn = ignored = 0.0
    neg_starts = {a for a, _ in negative}
    neg_ends = {b for _, b in negative}
    for a, b in positive:
        hits = [p for p in predicted if overlap(p, (a, b)) > 0]
        covered = sum(overlap(p, (a, b)) for p in hits)
        tp += covered
        fn += max(0.0, b - a - covered)
        bounded_start, bounded_end = a == 0 or a in neg_ends, b == duration or b in neg_starts
        event = dict(span=(a, b), fully_bounded=bounded_start and bounded_end,
                     recovered_complete=bounded_start and bounded_end and
                     any(start <= a and end >= b for start, end in hits),
                     missed_complete=bounded_start and bounded_end and not hits,
                     internal_selection_gaps=max(0, len(hits) - 1),
                     start_error_s=None, end_error_s=None)
        if hits:
            for name, edge, p, bounded in (('start', a, hits[0][0], bounded_start),
                                           ('end', b, hits[-1][1], bounded_end)):
                # An edge on an unknown boundary is itself ambiguous, even if
                # all the time strictly between the two edges is labeled.
                if bounded and not any(u <= p <= v or overlap((min(edge, p), max(edge, p)), (u, v))
                                       for u, v in unknown):
                    event[f'{name}_error_s'] = p - edge
        details.append(event)
    false, ambiguous = [], []
    for p in predicted:
        fp += sum(overlap(p, n) for n in negative)
        u = sum(overlap(p, n) for n in unknown)
        ignored += u
        if any(overlap(p, wanted) > 0 for wanted in positive):
            continue
        (ambiguous if u > 0 else false).append(p)
    result = dict(tp_s=tp, fp_s=fp, fn_s=fn, wanted_s=length(positive),
                  unwanted_s=length(negative), unknown_s=length(unknown),
                  selected_s=length(predicted), selected_unknown_s=ignored,
                  fully_bounded_wanted_breaks=sum(x['fully_bounded'] for x in details),
                  complete_breaks_recovered=sum(x['recovered_complete'] for x in details),
                  missed_complete_breaks=sum(x['missed_complete'] for x in details),
                  false_breaks=len(false), internal_selection_gaps=sum(x['internal_selection_gaps'] for x in details),
                  unclassified_predictions_without_wanted_overlap=len(ambiguous),
                  wanted_break_details=details, false_break_spans=false,
                  manual_queue=queue)
    summarize(result, details)
    return result


def summarize(result, details):
    result.update(ratios(*(result[k] for k in ('tp_s', 'fp_s', 'fn_s'))))
    for name in ('start', 'end'):
        key = f'{name}_error_s'
        result[f'{name}_boundary'] = edges([x[key] for x in details if x[key] is not None])


def aggregate(scores):
    result = {k: sum(x[k] for x in scores) for k in SUM_FIELDS}
    result['manual_queue'] = {k: sum(x['manual_queue'][k] for x in scores)
                              for k in scores[0]['manual_queue']}
    summarize(result, [event for x in scores for event in x['wanted_break_details']])
    return result
