#!/usr/bin/env python3
"""Keep the Dagda command line while using the pinned engine's runner."""
from pathlib import Path
import runpy

if __name__ == "__main__":
    script = Path(__file__).resolve().parents[1] / "engine/scripts/regress-pair.py"
    runpy.run_path(str(script), run_name="__main__")
