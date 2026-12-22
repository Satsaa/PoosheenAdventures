"""Build the same dependency-free kernels used by the native world_builder crate."""
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parent
src = root.parent / "rust" / "crates" / "builder" / "src"
output = root / "rust-core.wasm"
subprocess.run([
    "rustc", "--edition=2021", "--crate-type=cdylib", "--crate-name=world_builder",
    "--target=wasm32-unknown-unknown", "-O", "-C", "panic=abort", "-C", "strip=symbols",
    "-C", "lto=yes", str(src / "lib.rs"), "-o", str(output)
], check=True)
