"""Compare Blood's local handwriting workers to independent numerical references.

Optional check using uv run --python 3.13 --with onnxruntime --with numpy
python3 -B blood/tests/recognition.py. The editor itself uses neither package.
"""

import argparse
import json
from pathlib import Path
import subprocess

import numpy as np
import onnxruntime as ort

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "assets/handwriting"
CASES = [
    [[(10, 110), (210, 110)], [(110, 10), (110, 210)]],
    [[(50, 10), (150, 200), (5, 200), (50, 10)]],
    [[(10, 90), (100, 90), (170, 90)], [(14, 130), (110, 130), (190, 130)]],
    [[(10, 40), (65, 40), (145, 40)], [(110, 10), (145, 40), (110, 70)]],
    [[(0, 0)]],
    [[(90, 0), (100, 20), (110, 60), (100, 100), (80, 150), (30, 175), (0, 180)]],
]


def classify(binary, kind, strokes):
    data = {"tex": True, "options": {"engine": kind}, "ink": {
        "strokes": [[{"x": x, "y": y} for x, y in stroke] for stroke in strokes],
    }}
    reply = subprocess.run([binary, "--symbol-worker"], text=True, input=json.dumps(data),
                           capture_output=True, check=True, timeout=20)
    return [candidate["insert"] for candidate in json.loads(reply.stdout)]


def raster(strokes):
    points = np.vstack(strokes)
    center = (points.max(axis=0) + points.min(axis=0)) / 2
    scale = 204 / max(1, np.ptp(points, axis=0).max())
    xy = np.indices((224, 224))[::-1].transpose(1, 2, 0) + 0.5
    out = np.zeros((224, 224))
    for stroke in strokes:
        curve = 112 + (np.asarray(stroke) - center) * scale
        for a, z in zip(curve, curve[1:] if len(curve) > 1 else curve):
            t = np.clip(np.sum((xy - a) * (z - a), axis=-1) / max(np.sum((z - a) ** 2), 0.001), 0, 1)
            dist = np.linalg.norm(xy - (a + t[..., None] * (z - a)), axis=2)
            out = np.maximum(out, np.clip(4.5 - dist, 0, 1))
    return out[None, None].astype(np.float32)


def features(clouds):
    xy = np.clip((clouds + 0.5) * 6, 0, 6)
    base = xy.astype(int)
    fractions = xy - base
    features = np.zeros((len(clouds), 64), dtype=np.float32)
    for dx in range(2):
        for dy in range(2):
            fx = fractions[:, :, 0] if dx else 1 - fractions[:, :, 0]
            fy = fractions[:, :, 1] if dy else 1 - fractions[:, :, 1]
            indexes = (base[:, :, 1] + dy) * 8 + base[:, :, 0] + dx
            np.add.at(features, (np.arange(len(clouds))[:, None], indexes), fx * fy / 32)
    return features


def reference(strokes, clouds, bins, classes, labels):
    points = np.vstack(strokes)
    scale = np.ptp(points, axis=0).max()
    center = (points.max(axis=0) + points.min(axis=0)) / 2
    if scale:
        edges = np.concatenate([np.stack([s[:-1], s[1:]], axis=1) for s in strokes])
        lengths = np.linalg.norm(edges[:, 1] - edges[:, 0], axis=1)
        ends = np.cumsum(lengths)
        target = (np.arange(32) + 0.5) * ends[-1] / 32
        i = np.searchsorted(ends, target)
        t = ((ends[i] - target) / lengths[i])[:, None]
        query = (edges[i, 0] * t + edges[i, 1] * (1 - t) - center) / scale
    else:
        query = np.zeros((32, 2))
    query = query.astype(np.float32)
    distance = np.sum((bins - features(query[None])) ** 2, axis=1)
    candidates = {}
    for i in np.argsort(distance, kind="stable"):
        label = classes[i]
        if label not in candidates:
            if len(candidates) == 64:
                continue
            candidates[label] = []
        if len(candidates[label]) < 3:
            candidates[label].append(i)
    ranked = []
    for label, indices in candidates.items():
        distances = ((clouds[indices, None, :, :] - query[None, :, None, :]) ** 2).sum(axis=-1)
        distances = distances.min(axis=1).sum(axis=1) + distances.min(axis=2).sum(axis=1)
        ranked.append((distances.min(), label))
    return list(dict.fromkeys(labels[i]["tex"] for _, i in sorted(ranked)))


def check(binary):
    model = ort.InferenceSession(str(ASSETS / "detypify.onnx"), providers=["CPUExecutionProvider"])
    labels = json.loads((ASSETS / "symbols.json").read_text())
    for strokes in CASES:
        scores = model.run(None, {model.get_inputs()[0].name: raster(strokes)})[0].ravel()
        expected = list(dict.fromkeys(labels[i].get("tex") or labels[i]["char"] for i in np.argsort(-scores)[:16]))
        found = classify(binary, "detypify", strokes)
        assert found[:8] == expected[:8], (found, expected)
    print("PASS Detypify top eight commands against ONNX Runtime for", len(CASES), "drawings")
    labels = json.loads((ASSETS / "detexify-symbols.json").read_text())
    records = np.fromfile(ASSETS / "detexify-samples.bin", dtype="<u2").reshape(-1, 65)
    assert records.shape == (39494, 65)
    clouds = records[:, 1:].reshape(-1, 32, 2).astype(np.float32) / 65535 - 0.5
    bins = features(clouds)
    for strokes in CASES:
        expected = reference(strokes, clouds, bins, records[:, 0], labels)
        found = classify(binary, "detexify", strokes)
        assert found[:8] == expected[:8], (found, expected)
    print("PASS Detexify top eight commands against independent matching for", len(CASES), "drawings")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/ttt")
    check(parser.parse_args().binary.resolve())
