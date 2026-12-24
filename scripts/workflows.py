"""Read Actions workflows with the system YAML parser on macOS and Linux."""
from functools import lru_cache
import json
from pathlib import Path
import subprocess


@lru_cache
def workflow(path="workflows/checks.yml"):
    source = Path(__file__).resolve().parents[1] / ".github" / path
    return json.loads(subprocess.check_output([
        "ruby", "--disable-gems", "-ryaml", "-rjson", "-e",
        "puts JSON.generate(YAML.safe_load(STDIN.read))",
    ], input=source.read_bytes()))
