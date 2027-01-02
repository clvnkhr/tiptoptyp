"""Offline EditLens protocol and model-shape checks. Use the worker's dependencies."""
import collections
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "services"))
os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1")
import editlens


class LocalModel(unittest.TestCase):
    def test_transfer_counts_only_our_weights_once(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            cache = root / "base/.cache/huggingface/download"
            cache.mkdir(parents=True)
            (root / "adapter").mkdir()
            (root / "adapter/adapter_model.safetensors").write_bytes(b"head")
            (cache / "other.incomplete").write_bytes(b"ignored")
            name = "model-00001-of-00002.safetensors"
            (cache / f"part.{editlens.WEIGHTS[name]}.incomplete").write_bytes(b"abc")
            self.assertEqual(editlens.weight_bytes(root), 7)
            (root / "base" / name).write_bytes(b"finished")
            self.assertEqual(editlens.weight_bytes(root), 12)

    def test_approved_adapter_and_public_base(self):
        with patch("huggingface_hub.get_hf_file_metadata") as head:
            self.assertEqual(editlens.access_status(), 0)
        self.assertEqual(len(head.call_args_list), len(editlens.RELEASES))
        for call, (repo, revision, _, _) in zip(head.call_args_list, editlens.RELEASES):
            self.assertIn(f"/{repo}/resolve/{revision}/", call.args[0])
            self.assertIs(call.kwargs["token"], None if repo == editlens.ADAPTER else False)

    def test_failed_integrity_check_never_publishes_ready(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path = root / "adapter_model.safetensors"
            path.write_bytes(b"corrupt")
            with patch.object(editlens, "terms"), patch("huggingface_hub.hf_hub_download", return_value=path):
                with self.assertRaisesRegex(ValueError, "checksum"):
                    editlens.fetch(root)
            self.assertFalse(path.exists())
            self.assertFalse((root / "ready").exists())

    def test_boundaries(self):
        first = "🌊 This is the first line of an English paragraph with enough words\nfor a short but still useful writing example."
        second = "A second example. " * 105
        source = "Too short.\r\n \r\n" + first + "\n\n" + second
        parts = list(editlens.passages(source))
        self.assertEqual(len(parts), 3)
        encoded = source.encode()
        self.assertEqual(encoded[slice(*parts[0][:2])].decode(), first)
        for start, stop, clean in parts:
            self.assertEqual(editlens.clean(encoded[start:stop].decode()), clean)
        self.assertEqual(list(editlens.passages("0 " * 100)), [])
        self.assertEqual(editlens.clean("Sure, here's the rewrite.\n  Title  PAGE\n"), "title page")

    def test_forward_and_framing(self):
        # A tiny Llama and LoRA with the same four-bucket normalized head as
        # the published adapter. It checks the tensor path, not model accuracy.
        import torch
        import peft
        import transformers
        from tokenizers import Tokenizer, models, pre_tokenizers
        from torch import nn
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve() / "editlens-llama-3b-v1"
            with editlens.lease(root, True):
                tokenizer = Tokenizer(models.WordLevel({"<unk>": 0, "<eos>": 1, "the": 2}, unk_token="<unk>"))
                tokenizer.pre_tokenizer = pre_tokenizers.Whitespace()
                transformers.PreTrainedTokenizerFast(tokenizer_object=tokenizer, unk_token="<unk>",
                                                     eos_token="<eos>").save_pretrained(root / "base")
                config = transformers.LlamaConfig(vocab_size=3, hidden_size=16, intermediate_size=32,
                                                  num_hidden_layers=1, num_attention_heads=2, num_labels=4)
                model = transformers.LlamaForSequenceClassification(config)
                model.save_pretrained(root / "base")
                model.score = nn.Sequential(collections.OrderedDict(
                    norm=nn.LayerNorm(16), linear=nn.Linear(16, 4, bias=False)))
                adapter = peft.get_peft_model(model, peft.LoraConfig(
                    task_type="SEQ_CLS", r=2, lora_alpha=4, target_modules=["q_proj"],
                    modules_to_save=["score", "classifier", "score"]))
                with torch.no_grad():
                    layer = adapter.score.modules_to_save["default"]
                    layer.norm.weight.zero_()
                    layer.norm.bias.fill_(1)
                    layer.linear.weight.zero_()
                    layer.linear.weight[3].fill_(1)
                adapter.save_pretrained(root / "adapter")
            proc = subprocess.Popen([sys.executable, "-IB", editlens.__file__, "serve", root],
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            try:
                replies = editlens.packets(proc.stdout)
                for ticket, text, count in [(1, "the " * 45, 1), (2, "too short", 0), (3, "the " * 45, 1)]:
                    body = editlens.json.dumps(dict(id=ticket, method="score", params=text)).encode()
                    proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
                    proc.stdin.flush()
                    result = next(replies)
                    self.assertEqual(result["id"], ticket)
                    self.assertEqual(len(result["passages"]), count, result)
                    if count:
                        self.assertEqual(result["passages"][0]["score"], 100)
                proc.stdin.close()
                self.assertEqual(proc.wait(timeout=12), 0)
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(timeout=5)
                proc.stdout.close()
            if binary := os.environ.get("TTT_EDITLENS_TEST_BINARY"):
                self.check_editor(Path(binary).resolve(), root)

    def check_editor(self, binary, root):
        from document import workspace, wait_for
        from editlens_ui import caption, hover, PROFILE
        opts = SimpleNamespace(binary=binary, interactive=False)
        text = "= Test\n\n" + "the " * 30 + "\n"
        with workspace("Local.typ", text, opts, profile=PROFILE) as s:
            self.addCleanup(s.app.stdin.close)
            self.addCleanup(s.app.stdout.close)
            helpers = s.path.parent / "prefs/helpers"
            helpers.mkdir(exist_ok=True)
            folder = root.rename(helpers / root.name)
            (folder / "runtime").symlink_to(Path(sys.prefix))
            (folder / "ready").write_text(editlens.OWNER)
            s.trigger("writing.slop")
            def scored():
                state = s.post("state")["chrome"]
                self.assertNotIn(state["lens"], ("Unavailable", "Setup", "Too short"), state["lens_detail"])
                return state["lens"] == "1 of 1"

            wait_for("real local forward pass", scored, 30)
            self.assertIn("100/100", hover(s, "the")["title"])
            s.key("escape")
            s.button("writing.slop")
            self.assertTrue(s.post("state")["chrome"]["lens_warm"])
            s.trigger("writing.slop")
            wait_for("resident worker", lambda: caption(s) == "1 of 1")
            self.assertEqual(s.source(), text)
            print("PASS Blood editor → projection → local miniature Llama/LoRA → passage overlay", flush=True)


if __name__ == "__main__":
    unittest.main()
