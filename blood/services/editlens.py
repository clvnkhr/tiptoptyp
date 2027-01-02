"""Tiptoptyp's optional, local Pangram EditLens worker. Only install uses the network."""
import collections
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading

BASE = "unsloth/Llama-3.2-3B"
ADAPTER = "pangram/editlens_Llama-3.2-3B"
# The base weights and index match meta-llama/Llama-3.2-3B at 13afe512.
# Unsloth changes the tokenizer. Use the original tokenizer and configuration
# published by mlx-community, without loading any MLX weights or code.
RELEASES = (
    (ADAPTER, "b4a297be1d4c36a2a02c7709ae12f3c6626fae58", "adapter",
     ("adapter_config.json", "adapter_model.safetensors", "README.md")),
    ("mlx-community/Llama-3.2-3B-bf16", "60a99aaf43164077157d64bf909b7b61143c6a6d", "base",
     ("config.json", "special_tokens_map.json", "tokenizer_config.json", "tokenizer.json")),
    (BASE, "d4446454d87d51aa42e1fb174f25acc5f8762331", "base",
     ("model.safetensors.index.json", "model-00001-of-00002.safetensors",
      "model-00002-of-00002.safetensors")),
)
WEIGHTS = {
    "model-00001-of-00002.safetensors": "584d8d3e3f82f7964955174dfe5e3b1cf117a9d859f022cfdf7fcb884856e002",
    "model-00002-of-00002.safetensors": "4719a04514ec2f060240711b7c33ab21187cac730ecaba3040b7a0fd95a9cefb",
    "adapter_model.safetensors": "17162383955cfe1b15641cef1f853779f311ed03f955ee12fedbcde1e9f2d474",
}
LLAMA_TERMS = "https://raw.githubusercontent.com/meta-llama/llama-models/a059b09c423d05633c039e1874581da5f855b044/models/llama3_2/"
REQUIREMENTS = ("torch==2.9.1", "transformers==4.57.3", "peft==0.18.0",
                "huggingface-hub==0.36.0", "safetensors==0.7.0", "emoji==2.15.0")
OWNER = "tiptoptyp.editlens.v1"
MIN_WORDS = 20
MAX_LENGTH = 1024


@contextlib.contextmanager
def lease(root, installing):
    # Foundation abbreviates /private/var in macOS temporary profiles.
    canonical = root.resolve()
    alias = sys.platform == "darwin" and root.is_relative_to("/var") and canonical == Path("/private" + str(root))
    if not root.is_absolute() or (not alias and canonical != root) or root.name != "editlens-llama-3b-v1":
        raise ValueError("Unexpected installation path")
    if installing:
        root.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(root, os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY)
    try:
        fcntl.flock(fd, (fcntl.LOCK_EX if installing else fcntl.LOCK_SH) | fcntl.LOCK_NB)
        if not os.path.samefile(root, fd) or os.fstat(fd).st_uid != os.getuid():
            raise ValueError("Installation changed")
        marker = root / "owner"
        if installing and not any(root.iterdir()):
            with marker.open("x") as out:
                out.write(OWNER)
        if marker.is_symlink() or marker.read_text() != OWNER:
            raise ValueError("Not a managed installation")
        yield
    finally:
        os.close(fd)


def install(root):
    """Keep the environment, weights and any resumable partial downloads together."""
    runtime = root / "runtime"
    python = runtime / "bin/python"
    if runtime.is_symlink() or (root / "ready").is_symlink():
        raise ValueError("Untrusted runtime path")
    if not python.exists():
        subprocess.run(["uv", "venv", "--no-config", "--python", sys.executable, runtime], check=True)
    subprocess.run(["uv", "pip", "install", "--no-config", "--python", python, *REQUIREMENTS], check=True)
    with transfer_progress(root):
        return subprocess.run([python, "-IB", Path(__file__).resolve(), "fetch", root]).returncode


def weight_bytes(root):
    # Hub local_dir renames each partial file atomically. Count a shard once,
    # including resumed transfers, without walking the runtime or reading weights.
    size = 0
    for file, digest in WEIGHTS.items():
        folder = root / ("adapter" if file.startswith("adapter_") else "base")
        try:
            size += (folder / file).stat().st_size
        except FileNotFoundError:
            partial = folder / ".cache/huggingface/download"
            for path in partial.glob(f"*.{digest}.incomplete"):
                with contextlib.suppress(FileNotFoundError):
                    size += path.stat().st_size
                    break
    return size


@contextlib.contextmanager
def transfer_progress(root):
    done = threading.Event()

    def report():
        last = 0
        while not done.wait(1):
            size = weight_bytes(root)
            if size > last:
                reply(0, bytes=size)
                last = size

    thread = threading.Thread(target=report, daemon=True)
    thread.start()
    try:
        yield
    finally:
        done.set()
        thread.join()


def access_status():
    from huggingface_hub import get_hf_file_metadata, hf_hub_url
    from huggingface_hub.errors import HfHubHTTPError
    # Only the adapter needs a grant. Never send credentials to the public repositories.
    for repo, revision, name, files in RELEASES:
        try:
            get_hf_file_metadata(hf_hub_url(repo, files[0], revision=revision),
                                 token=None if repo == ADAPTER else False)
        except HfHubHTTPError as exc:
            if exc.response is not None and exc.response.status_code in (401, 403):
                if repo != ADAPTER:
                    return 21
                reason = str(exc).lower()
                if "rejected" in reason or "declined" in reason:
                    return 25
                if "awaiting" in reason or "pending" in reason:
                    return 27
                return 22
            raise
    return 0


def terms(root):
    from urllib.request import urlopen
    for file, expected in (
        ("LICENSE", "8cc15535a8a34b41888f644b339a1a9eb428af793a4f5e24df58a3e5b1487d74"),
        ("USE_POLICY.md", "40e2777d7faa6beaf98400654170f414d8ab29b921b5163ad4ea0a1d39894201"),
    ):
        with urlopen(LLAMA_TERMS + file, timeout=30) as response:
            data = response.read(65536)
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError("Unexpected Llama terms")
        (root / file).write_bytes(data)
    (root / "NOTICE").write_text("Llama 3.2 is licensed under the Llama 3.2 Community License, "
                                  "Copyright © Meta Platforms, Inc. All Rights Reserved.\n")


def fetch(root):
    from huggingface_hub import hf_hub_download
    terms(root)
    for repo, revision, name, files in RELEASES:
        if (root / name).is_symlink():
            raise ValueError("Untrusted model path")
        for filename in files:
            path = Path(hf_hub_download(repo, filename, revision=revision, local_dir=root / name,
                                        token=None if repo == ADAPTER else False))
            if filename in WEIGHTS:
                with path.open("rb") as handle:
                    valid = hashlib.file_digest(handle, "sha256").hexdigest() == WEIGHTS[filename]
                if not valid:
                    path.unlink()
                    raise ValueError("Unexpected model checksum")
    from safetensors import safe_open
    with safe_open(root / "adapter/adapter_model.safetensors", framework="pt") as tensors:
        if tensors.get_slice("base_model.model.score.linear.weight").get_shape() != [4, 3072]:
            raise ValueError("Unexpected score head")
    tmp = root / "ready.tmp"
    tmp.write_text(OWNER)
    tmp.replace(root / "ready")
    return 0


def clean(text):
    """Match the English preprocessing used by Pangram's EditLens inference script."""
    import emoji
    text = emoji.demojize(text).split("</think>", 1)[-1]
    lines = [line for line in text.splitlines() if line.strip()]
    if len(lines) > 1:
        first = re.sub(r"^[^a-zA-Z0-9]*", "", lines[0])
        if first.startswith(("Sure", "Here", "Abstract", "Title", "I'm happy to help", "Certainly")):
            text = " ".join(lines[1:])
    return " ".join(text.lower().split())


def passages(text):
    """Keep paragraph boundaries and split long paragraphs near sentence ends."""
    raw = text.encode("utf-8")
    start = 0
    for gap in re.finditer(rb"\r?\n[ \t\r]*\n+|\Z", raw):
        paragraph = raw[start:gap.start()]
        words = list(re.finditer(rb"\S+", paragraph))
        i = 0
        while len(words) - i >= MIN_WORDS:
            end = len(words)
            if end - i > 200:
                stop = min(i + 175, end - MIN_WORDS)
                end = next((j for j in range(stop, i + 99, -1)
                            if paragraph[words[j - 1].end() - 1] in b".!?"), stop)
            left, right = words[i].start(), words[end - 1].end()
            if right - left <= 32768:
                body = clean(paragraph[left:right].decode("utf-8"))
                if len(re.findall(r"\b[^\W\d_]+\b", body)) >= MIN_WORDS:
                    yield start + left, start + right, body
            i = end
        start = gap.end()


def load_model(root, device):
    import torch
    from peft import PeftModel
    from safetensors.torch import load_file
    from transformers import AutoModelForSequenceClassification, AutoTokenizer
    base, adapter = root / "base", root / "adapter"
    dtype = torch.bfloat16 if device == "mps" else torch.float32
    tokenizer = AutoTokenizer.from_pretrained(base, local_files_only=True)
    tokenizer.pad_token = tokenizer.eos_token
    tokenizer.padding_side = "left"
    saved = load_file(adapter / "adapter_model.safetensors")
    prefix = "base_model.model.score."
    head = {k[len(prefix):]: v for k, v in saved.items() if k.startswith(prefix)}
    if head["linear.weight"].shape[0] != 4:
        raise ValueError("Expected four EditLens buckets")
    model = AutoModelForSequenceClassification.from_pretrained(
        base, local_files_only=True, use_safetensors=True, num_labels=4, dtype=dtype)
    model.config.pad_token_id = tokenizer.pad_token_id
    # The released classifier includes LayerNorm. A vanilla Llama linear
    # head would silently discard both trained normalization parameters.
    width = model.config.hidden_size
    model.score = torch.nn.Sequential(collections.OrderedDict(
        norm=torch.nn.LayerNorm(width), linear=torch.nn.Linear(width, 4, bias=False)))
    model.score.load_state_dict(head, strict=True)
    model.score.to(dtype=dtype)
    model = PeftModel.from_pretrained(model, adapter, local_files_only=True,
                                      autocast_adapter_dtype=False)
    model.to(device=device, dtype=dtype).eval()
    return model, tokenizer


def score(logits):
    probs = logits.float().softmax(dim=-1)
    return round(sum(i * p for i, p in enumerate(probs.tolist())) * 100 / (len(probs) - 1))


class Detector:
    def __init__(self, root):
        import torch
        self.device = "mps" if torch.backends.mps.is_available() and torch.backends.mps.is_macos_or_newer(14, 0) else "cpu"
        self.model, self.tokenizer = load_model(root, self.device)
        self.cache = collections.OrderedDict()

    def evaluate(self, passage):
        import torch
        key = hashlib.sha256(passage.encode()).digest()
        if key in self.cache:
            self.cache.move_to_end(key)
            return self.cache[key]
        inputs = self.tokenizer(passage, return_tensors="pt", truncation=False)
        if inputs.input_ids.shape[-1] > MAX_LENGTH:
            return None
        with torch.inference_mode():
            value = score(self.model(**inputs.to(self.device), use_cache=False).logits[0])
        self.cache[key] = value
        if len(self.cache) > 1024:
            self.cache.popitem(last=False)
        return value


def packets(stream):
    while header := stream.readline(128):
        if not header.startswith(b"Content-Length: ") or stream.readline(4) != b"\r\n":
            raise ValueError("Bad frame")
        size = int(header.split(b":")[1])
        if not 0 < size <= 16 * 1024 * 1024:
            raise ValueError("Frame too large")
        yield json.loads(stream.read(size))


def reply(ticket, **fields):
    packet = json.dumps(dict(id=ticket, **fields), separators=(",", ":")).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(packet) + packet)
    sys.stdout.buffer.flush()


def serve(root):
    # One running forward pass and one replaceable request. A later edit
    # cancels the rest of the previous document, including cached passages.
    changed = threading.Condition()
    pending = None
    closed = False

    def read():
        nonlocal pending, closed
        try:
            for req in packets(sys.stdin.buffer):
                with changed:
                    pending = req
                    req = None
                    changed.notify()
        finally:
            with changed:
                closed = True
                changed.notify()

    threading.Thread(target=read, daemon=True).start()
    detector = None
    while True:
        with changed:
            changed.wait_for(lambda: closed or pending is not None)
            if closed:
                return 0
            req, pending = pending, None
        if req["method"] == "cancel":
            continue
        ticket = req["id"]
        try:
            spans = []
            skipped = 0
            for left, right, passage in passages(req["params"]):
                if pending or closed:
                    break
                if detector is None:
                    detector = Detector(root)
                if pending or closed:
                    break
                value = detector.evaluate(passage)
                if value is None:
                    skipped += 1
                    continue
                spans.append(dict(start=left, end=right, score=value))
                if len(spans) % 16 == 0:
                    reply(ticket, progress=len(spans))
            if not pending and not closed:
                reply(ticket, passages=spans, skipped=skipped)
        except Exception:
            reply(ticket, failed=True)
        finally:
            req = passage = None


def main():
    op, path = sys.argv[1:]
    root = Path(path)
    os.umask(0o077)
    os.environ.update(HF_HUB_DISABLE_TELEMETRY="1", HF_HUB_DISABLE_PROGRESS_BARS="1", HF_HUB_DOWNLOAD_TIMEOUT="60",
                      HF_HUB_DISABLE_XET="1", TOKENIZERS_PARALLELISM="false")
    if op == "install":
        access = access_status()
        if access:
            return access
        with lease(root, True):
            return install(root)
    if op == "fetch":
        return fetch(root)
    if op == "serve":
        os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1")
        with lease(root, False):
            return serve(root)
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except BlockingIOError:
        sys.exit(23)
    except Exception:
        # Never send text, provider responses, local paths or tokens to the UI.
        sys.exit(1)
