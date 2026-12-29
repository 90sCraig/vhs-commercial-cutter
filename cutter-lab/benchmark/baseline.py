#!/usr/bin/env python3
"""Run the existing Cutter Lab scanner twice per capture and score its defaults."""

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import subprocess
import sys
import time

from scoring import aggregate, labels, number, score, selections

REPO = Path(__file__).resolve().parents[2]
BENCHMARK = Path(__file__).resolve().parent
CLOCK_EPS = 0.001  # container duration / receipt clock agreement (seconds)
SAMPLE_EPS = 0.101  # detect.rs samples at 10 fps; allow one terminal sample + CLOCK_EPS
MIN_REAL_TAPES = 5


@dataclass
class Tape:
    tape_id: str
    source: Path
    digest: str
    source_stat: tuple
    duration: float
    positive: list
    negative: list
    unknown: list


def read_json(path):
    with path.open(encoding='utf-8') as stream:
        return json.load(stream)


def write_json(path, data):
    with path.open('x', encoding='utf-8') as stream:
        json.dump(data, stream, indent=2, allow_nan=False)
        stream.write('\n')


def fingerprint(path):
    st = path.stat()
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


def sha256(path):
    with path.open('rb') as source:
        digest = hashlib.file_digest(source, 'sha256').hexdigest()
    return digest


def inspect_media(ffprobe, env, source):
    raw = subprocess.check_output([ffprobe, '-v', 'error', '-show_format',
                                   '-show_streams', '-of', 'json', source], env=env)
    info = json.loads(raw)
    if not any(s.get('codec_type') == 'video' for s in info.get('streams', [])):
        raise ValueError('source has no video stream')
    duration = number(float(info.get('format', {}).get('duration', 'nan')), 'probe duration')
    if duration <= 0:
        raise ValueError('duration must be positive')
    return duration


def prepare(manifest, mode, probe):
    data = read_json(manifest)
    if not isinstance(data, dict) or type(data.get('schema')) is not int or data['schema'] != 1:
        raise ValueError('manifest must be a schema 1 object')
    entries = data.get('tapes')
    minimum = 1 if mode == 'synthetic' else MIN_REAL_TAPES
    if not isinstance(entries, list) or len(entries) < minimum:
        raise ValueError(f'{mode} mode requires at least {minimum} complete distinct tapes')
    seen_ids, seen_paths, seen_digests = set(), set(), set()
    pending = []
    for entry in entries:
        if not isinstance(entry, dict):
            raise ValueError('tape entry must be an object')
        key = entry.get('id')
        if not isinstance(key, str) or not key.strip() or key != key.strip() or key.casefold() in seen_ids:
            raise ValueError('tape IDs must be nonempty, trimmed and unique (case-insensitive)')
        raw_path = entry.get('source')
        if not isinstance(raw_path, str) or not raw_path:
            raise ValueError(f'{key}: source path is required')
        source = (manifest.parent / raw_path).resolve(strict=True)
        if not source.is_file() or source in seen_paths:
            raise ValueError(f'{key}: use distinct regular files')
        expected = number(entry.get('duration_s'), f'{key}: duration_s')
        if expected <= 0:
            raise ValueError(f'{key}: duration must be positive')
        claimed = entry.get('sha256')
        if mode != 'synthetic':
            if source.is_relative_to(REPO):
                raise ValueError(f'{key}: keep real media outside the repository')
            if entry.get('complete_capture') is not True:
                raise ValueError(f'{key}: complete_capture must attest to a whole original transfer')
        if (mode != 'synthetic' or claimed is not None) and (
                not isinstance(claimed, str) or not re.fullmatch('[0-9a-f]{64}', claimed)):
            raise ValueError(f'{key}: expected lowercase SHA-256 digest')
        positive, negative, unknown = labels(entry.get('wanted'), entry.get('unwanted'), expected)
        if mode == 'real' and unknown:
            raise ValueError(f'{key}: incomplete annotations; use partial mode for labeled-only scoring')
        pending.append((key, source, expected, claimed, positive, negative))
        seen_ids.add(key.casefold())
        seen_paths.add(source)
    tapes = []
    for key, source, expected, claimed, positive, negative in pending:
        source_stat = fingerprint(source)
        duration = probe(source)
        if abs(duration - expected) > CLOCK_EPS:
            raise ValueError(f'{key}: ffprobe duration disagrees with manifest')
        # Map the manifest EOF to the independently probed EOF within CLOCK_EPS.
        positive, negative, unknown = labels(
            [(a, duration if b == expected else b) for a, b in positive],
            [(a, duration if b == expected else b) for a, b in negative], duration)
        if mode == 'real' and unknown:
            raise ValueError(f'{key}: labels do not cover the probed duration')
        digest = sha256(source)
        if fingerprint(source) != source_stat or (claimed is not None and claimed != digest):
            raise ValueError(f'{key}: source changed or SHA-256 does not match')
        if digest in seen_digests:
            raise ValueError(f'{key}: duplicate source bytes')
        seen_digests.add(digest)
        tapes.append(Tape(key, source, digest, source_stat, duration, positive, negative, unknown))
    return tapes


def planned_windows(duration):
    start = 0.0
    while start < duration:
        end = 120.0 if start == 0 and duration > 900.0 else min(start + 600.0, duration)
        left, right = max(0.0, start - 75.0), min(duration, end + 75.0)
        yield left, right - left
        start = end


def validate_receipt(receipt, duration, warm):
    if receipt.get('version') != 14 or receipt.get('mode') != 'cpu':
        raise ValueError('unsupported analysis receipt (expected CPU/version 14)')
    source_id = receipt.get('source_id')
    if not isinstance(source_id, str) or not re.fullmatch('[0-9a-f]{16}', source_id):
        raise ValueError('invalid scanner source_id')
    if abs(number(receipt.get('duration_s'), 'receipt duration') - duration) > CLOCK_EPS:
        raise ValueError('receipt duration disagrees with independent probe')
    wall = number(receipt.get('wall_s'), 'scanner wall time')
    if wall <= 0:
        raise ValueError('invalid scanner wall time')
    expected = list(planned_windows(duration))
    windows = receipt.get('windows')
    if not isinstance(windows, list) or len(windows) != len(expected):
        raise ValueError('receipt missing expected measurement windows')
    reused = receipt.get('cached_windows')
    if type(reused) is not int or reused != (len(expected) if warm else 0):
        raise ValueError('unexpected scanner cache reuse')
    for n, (window, (start, length)) in enumerate(zip(windows, expected), 1):
        if not isinstance(window, dict):
            raise ValueError(f'invalid measurement window {n}')
        got_start = number(window.get('from_s'), 'measurement window start')
        got_length = number(window.get('length_s'), 'measurement window length')
        if (abs(got_start - start) > CLOCK_EPS or got_length <= 0 or
                not length - SAMPLE_EPS <= got_length <= length + CLOCK_EPS):
            raise ValueError(f'incomplete or shifted measurement window {n}')
    rows = receipt.get('segments')
    selections(rows, duration)
    if (rows[0]['start'] > CLOCK_EPS or duration - rows[-1]['end'] > SAMPLE_EPS or
            any(right['start'] - left['end'] > CLOCK_EPS for left, right in zip(rows, rows[1:]))):
        raise ValueError('segments do not span capture clock')
    return wall


def run_child(argv, cwd, env, phase):
    # wait4 yields each invocation's own high-water RSS. RUSAGE_CHILDREN would
    # retain the highest previous scan and misreport later, smaller invocations.
    with (cwd / f'{phase}.log').open('xb') as log:
        start = time.perf_counter()
        child = subprocess.Popen(argv, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                 stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            _, status, usage = os.wait4(child.pid, 0)
        except KeyboardInterrupt:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            _, status, _ = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            raise
        child.returncode = os.waitstatus_to_exitcode(status)
        elapsed = time.perf_counter() - start
    if child.returncode:
        raise ValueError(f'{phase} scanner exit {child.returncode}; see {cwd / (phase + ".log")}')
    if usage.ru_maxrss <= 0:
        raise ValueError(f'{phase}: Linux wait4 did not provide peak RSS')
    return elapsed, usage.ru_maxrss


def run_tape(tape, binary, cwd, env):
    baseline = None
    measurements = {}
    for phase in ('cold', 'cached'):
        if fingerprint(tape.source) != tape.source_stat:
            raise ValueError(f'{tape.tape_id}: source changed after preflight')
        elapsed, rss = run_child([binary, tape.source, '--scan'], cwd, env, phase)
        if fingerprint(tape.source) != tape.source_stat:
            raise ValueError(f'{tape.tape_id}: source changed during scan')
        projects = list((cwd / 'CutterProjects').glob('*/analysis-cpu.json'))
        if len(projects) != 1:
            raise ValueError(f'{tape.tape_id}: expected one fresh CPU receipt')
        receipt = read_json(projects[0])
        if not isinstance(receipt, dict):
            raise ValueError('analysis receipt must be an object')
        wall = validate_receipt(receipt, tape.duration, phase == 'cached')
        if (projects[0].parent.name != receipt['source_id'] or
                read_json(projects[0].with_name('suggestions.json')) != receipt['segments']):
            raise ValueError(f'{tape.tape_id}: receipt does not match scanner project suggestions')
        comparable = tuple(receipt[k] for k in ('source_id', 'duration_s', 'windows', 'segments'))
        if baseline is not None and comparable != baseline:
            raise ValueError(f'{tape.tape_id}: cold/cached result drift')
        baseline = comparable
        shutil.copyfile(projects[0], cwd / f'{phase}-receipt.json')
        measurements[phase] = {'elapsed_s': elapsed, 'elapsed_over_duration': elapsed / tape.duration,
                               'scanner_wall_s': wall, 'peak_rss_kib': rss,
                               'cached_windows': receipt['cached_windows'], 'windows': len(receipt['windows'])}
    return {'id': tape.tape_id, 'source_sha256': tape.digest, 'duration_s': tape.duration,
            'scanner_source_id': receipt['source_id'], 'run_directory': cwd.name,
            'measurements': measurements,
            'score': score(receipt['segments'], tape.positive, tape.negative, tape.unknown, tape.duration)}


def aggregate_measurements(results):
    duration = sum(r['duration_s'] for r in results)
    out = {'duration_s': duration}
    for phase in ('cold', 'cached'):
        measures = [r['measurements'][phase] for r in results]
        elapsed = sum(m['elapsed_s'] for m in measures)
        out[phase] = {'elapsed_s': elapsed, 'elapsed_over_duration': elapsed / duration,
                      'scanner_wall_s': sum(m['scanner_wall_s'] for m in measures),
                      'max_peak_rss_kib': max(m['peak_rss_kib'] for m in measures),
                      'cached_windows': sum(m['cached_windows'] for m in measures),
                      'windows': sum(m['windows'] for m in measures)}
    return out


def main(args):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True, help='new run directory (must not exist)')
    parser.add_argument('--mode', choices=('real', 'partial', 'synthetic'), default='real')
    options = parser.parse_args(args)
    if sys.platform != 'linux':
        raise ValueError('Linux is required for per-invocation wait4 peak RSS')
    binary = options.binary.resolve(strict=True)
    manifest = options.manifest.resolve(strict=True)
    output = options.output.resolve()
    if options.mode != 'synthetic' and (manifest.is_relative_to(REPO) or output.is_relative_to(REPO)):
        raise ValueError('keep real manifests and outputs outside the repository')
    if options.mode == 'synthetic' and output.is_relative_to(REPO) and not output.is_relative_to(BENCHMARK):
        raise ValueError('place synthetic repository output under benchmark/')
    if output.exists():
        raise ValueError('output directory must not already exist (cold cache isolation)')
    env = {k: v for k, v in os.environ.items() if not k.startswith('CUTTER_')}
    # The scanner finds FFmpeg and ffprobe on PATH from its new working directory.
    env['LC_ALL'] = 'C'
    env['PATH'] = os.pathsep.join(str(Path(p).resolve()) for p in os.get_exec_path(env))
    ffmpeg, ffprobe = (shutil.which(name, path=env['PATH']) for name in ('ffmpeg', 'ffprobe'))
    if not ffmpeg or not ffprobe:
        raise ValueError('ffmpeg and ffprobe are required on PATH')
    bin_stat = fingerprint(binary)
    provenance = {'binary_sha256': sha256(binary), 'manifest_sha256': sha256(manifest),
                  'ffmpeg': subprocess.check_output([ffmpeg, '-version'], text=True, env=env),
                  'ffprobe': subprocess.check_output([ffprobe, '-version'], text=True, env=env),
                  'platform': platform.platform(), 'python': platform.python_version()}
    tapes = prepare(manifest, options.mode, lambda source: inspect_media(ffprobe, env, source))
    if sha256(manifest) != provenance['manifest_sha256']:
        raise ValueError('manifest changed during preflight')
    output.mkdir(mode=0o700)
    env['TMPDIR'] = str(output)
    results = []
    for index, tape in enumerate(tapes, 1):
        cwd = output / f'tape-{index:03d}'
        cwd.mkdir(mode=0o700)
        results.append(run_tape(tape, binary, cwd, env))
    if fingerprint(binary) != bin_stat:
        raise ValueError('scanner binary changed during the run')
    report = {'schema': 1, 'mode': options.mode,
              'accuracy_scope': {'real': 'fully_labeled_complete_captures',
                                 'partial': 'labeled_spans_only_not_full_tape_accuracy',
                                 'synthetic': 'synthetic_smoke_not_real_accuracy'}[options.mode],
              'tape_count': len(results), 'provenance': provenance, 'tapes': results,
              'aggregate_measurements': aggregate_measurements(results),
              'aggregate_score': aggregate([r['score'] for r in results])}
    temporary = output / 'report.tmp'
    write_json(temporary, report)
    temporary.rename(output / 'report.json')
    print(f"{options.mode}: {len(results)} complete cold/cached scan pair(s); {output / 'report.json'}")


if __name__ == '__main__':
    try:
        main(sys.argv[1:])
    except KeyboardInterrupt:
        print('baseline refused: interrupted', file=sys.stderr)
        sys.exit(130)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f'baseline refused: {error}', file=sys.stderr)
        sys.exit(1)
