#!/usr/bin/env python3
"""Regression checks for fuzz failure preservation and WASM size comparisons."""

import importlib.util
import json
import os
import struct
import subprocess
import tarfile
import tempfile
import unittest
import unittest.mock
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location(
    "wasm_sizes", SCRIPTS / "wasm-size-report.py"
)
WASM_SIZES = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(WASM_SIZES)

ABI_SPEC = importlib.util.spec_from_file_location(
    "abi_diff", SCRIPTS / "abi-diff-report.py"
)
ABI_DIFF = importlib.util.module_from_spec(ABI_SPEC)
ABI_SPEC.loader.exec_module(ABI_DIFF)


class SizeReportTests(unittest.TestCase):
    def test_reads_raw_bytes_using_cargo_artifact_name(self):
        metadata = {
            "workspace_members": ["invoice-escrow"],
            "packages": [
                {
                    "id": "invoice-escrow",
                    "name": "invoice-escrow",
                    "targets": [
                        {"name": "invoice_escrow", "crate_types": ["cdylib", "rlib"]},
                        {"name": "integration_tests", "crate_types": ["bin"]},
                    ],
                },
                {"id": "dependency", "name": "dependency", "targets": []},
            ],
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / "target/wasm32-unknown-unknown/release"
            output.mkdir(parents=True)
            (output / "invoice_escrow.wasm").write_bytes(bytes(range(256)))
            with unittest.mock.patch.object(
                WASM_SIZES.subprocess, "check_output", return_value=json.dumps(metadata)
            ):
                self.assertEqual(
                    WASM_SIZES.sizes(root, root / "target", "wasm32-unknown-unknown"),
                    {
                        (
                            "invoice-escrow",
                            "invoice_escrow",
                            "wasm32-unknown-unknown",
                        ): 256
                    },
                )

    def test_changes_are_keyed_by_package_artifact_and_target(self):
        split = ("split", "split", "wasm32-unknown-unknown")
        factory = ("factory", "factory", "wasm32-unknown-unknown")
        removed = ("old", "old", "wasm32-unknown-unknown")
        added = ("new", "new", "wasm32-unknown-unknown")
        text = WASM_SIZES.report(
            {split: 100, factory: 200, removed: 50},
            {split: 125, factory: 200, added: 60},
            "base-commit",
        )
        self.assertIn("`base-commit`", text)
        self.assertIn("| 100 | 125 | +25 | changed |", text)
        self.assertIn("| 200 | 200 | +0 | unchanged |", text)
        self.assertIn("| 50 | — | — | removed |", text)
        self.assertIn("| — | 60 | — | added |", text)

    def test_missing_wasm_is_an_error(self):
        with (
            tempfile.TemporaryDirectory() as directory,
            unittest.mock.patch.object(
                WASM_SIZES.subprocess,
                "check_output",
                return_value=b'{"workspace_members":["split"],"packages":[{"id":"split",'
                b'"name":"split","targets":[{"name":"split","crate_types":["cdylib"]}]}]}',
            ),
            self.assertRaises(FileNotFoundError),
        ):
            WASM_SIZES.sizes(Path(directory), Path(directory), "wasm32-unknown-unknown")


class FuzzReplayTests(unittest.TestCase):
    def run_target(self, exit_code, seed="12345"):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        binaries = root / "bin"
        binaries.mkdir()
        # A synthetic crashing invocation also simulates failed minimization:
        # neither may discard the reproducer or turn the job green.
        commands = {
            "cargo": """#!/usr/bin/env bash
set -eu
if [[ $* == 'fuzz --version' ]]; then echo cargo-fuzz-test; exit; fi
printf '%s\\n' "$*" >> calls
if [[ $2 == tmin ]]; then
  printf 't' > fuzz/artifacts/fuzz_synthetic/minimized-from-input
  exit 1
fi
if [[ $SYNTHETIC_EXIT != 0 ]]; then
  printf 'trigger' > fuzz/artifacts/fuzz_synthetic/crash-input
fi
exit "$SYNTHETIC_EXIT"
""",
            "rustc": "#!/bin/sh\necho rustc-test\n",
            "git": "#!/bin/sh\necho test-commit\n",
        }
        for name, contents in commands.items():
            path = binaries / name
            path.write_text(contents)
            path.chmod(0o755)
        corpus = root / "fuzz/corpus/fuzz_synthetic"
        corpus.mkdir(parents=True)
        (corpus / "seed_zeros").write_bytes(b"\0\0")
        (root / "Cargo.lock").write_text("workspace lock")
        (root / "fuzz/Cargo.lock").write_text("fuzz lock")
        env = dict(
            os.environ,
            PATH=f"{binaries}:{os.environ['PATH']}",
            FUZZ_SEED=seed,
            SYNTHETIC_EXIT=str(exit_code),
            GITHUB_STEP_SUMMARY=str(root / "summary"),
        )
        result = subprocess.run(
            ["bash", str(SCRIPTS / "run-fuzz.sh"), "fuzz_synthetic"],
            cwd=root,
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        return root, result

    def test_failure_preserves_input_and_replay_command(self):
        root, result = self.run_target(77)
        self.assertEqual(result.returncode, 77, result.stderr)
        artifacts = root / "fuzz/artifacts/fuzz_synthetic"
        self.assertEqual((artifacts / "crash-input").read_bytes(), b"trigger")
        self.assertIn(
            "cargo fuzz run fuzz_synthetic fuzz/artifacts/fuzz_synthetic/crash-input -- -runs=1",
            (artifacts / "REPLAY.md").read_text(),
        )
        self.assertIn("fuzz tmin", (root / "calls").read_text())
        self.assertEqual((artifacts / "minimized-from-input").read_bytes(), b"t")
        self.assertIn(
            "fuzz/artifacts/fuzz_synthetic/minimized-from-input -- -runs=1",
            (artifacts / "REPLAY.md").read_text(),
        )
        with tarfile.open(artifacts / "initial-corpus.tar") as archive:
            self.assertEqual(
                archive.extractfile("fuzz/corpus/fuzz_synthetic/seed_zeros").read(),
                b"\0\0",
            )

    def test_success_logs_effective_seed_and_invocation(self):
        root, result = self.run_target(0)
        self.assertEqual(result.returncode, 0, result.stderr)
        summary = (root / "summary").read_text()
        self.assertIn("test-commit", summary)
        self.assertIn("-seed=12345 -max_total_time=60", summary)
        self.assertIn("fuzz run fuzz_synthetic fuzz/corpus/fuzz_synthetic", summary)
        self.assertNotIn("tmin", (root / "calls").read_text())

    def test_invalid_seeds_never_invoke_the_fuzzer(self):
        for seed in ("0", "0123", "-1", "2147483648", "999999999999999999999"):
            with self.subTest(seed=seed):
                root, result = self.run_target(0, seed)
                self.assertEqual(result.returncode, 2)
                self.assertFalse((root / "calls").exists())


def _xdr_str(text: str) -> bytes:
    raw = text.encode("utf-8")
    pad = (-len(raw)) & 3
    return struct.pack(">I", len(raw)) + raw + (b"\x00" * pad)


def _xdr_fn(name: str, inputs: list[tuple[str, int]], output_tag: int) -> bytes:
    out = [struct.pack(">I", 0), _xdr_str(""), _xdr_str(name), struct.pack(">I", len(inputs))]
    for arg_name, arg_tag in inputs:
        out.extend([_xdr_str(""), _xdr_str(arg_name), struct.pack(">I", arg_tag)])
    out.extend([struct.pack(">I", 1), struct.pack(">I", output_tag)])
    return b"".join(out)


def _xdr_struct(name: str, fields: list[tuple[str, int]]) -> bytes:
    out = [
        struct.pack(">I", 1),
        _xdr_str(""),
        _xdr_str(""),
        _xdr_str(name),
        struct.pack(">I", len(fields)),
    ]
    for fname, ftag in fields:
        out.extend([_xdr_str(""), _xdr_str(fname), struct.pack(">I", ftag)])
    return b"".join(out)


def _wrap_wasm_custom_section(section_name: str, payload: bytes) -> bytes:
    name_bytes = section_name.encode("utf-8")
    body = bytes([len(name_bytes)]) + name_bytes + payload

    def uleb128(n: int) -> bytes:
        buf = bytearray()
        while True:
            b = n & 0x7F
            n >>= 7
            if n:
                buf.append(b | 0x80)
            else:
                buf.append(b)
                return bytes(buf)

    return b"\x00asm\x01\x00\x00\x00\x00" + uleb128(len(body)) + body


class AbiDiffReportTests(unittest.TestCase):
    def _write_pkg(self, root: Path, pkg_name: str, artifact_name: str, wasm_bytes: bytes):
        out = root / "target/wasm32-unknown-unknown/release"
        out.mkdir(parents=True, exist_ok=True)
        (out / f"{artifact_name}.wasm").write_bytes(wasm_bytes)
        return {
            "workspace_members": [pkg_name],
            "packages": [
                {
                    "id": pkg_name,
                    "name": pkg_name,
                    "targets": [
                        {"name": artifact_name, "crate_types": ["cdylib"]},
                    ],
                }
            ],
        }

    def test_identical_builds_report_unchanged(self):
        spec = _xdr_fn("create_invoice", [("amount", 11)], 6) + _xdr_struct(
            "EscrowInvoice", [("total_amount", 11)]
        )
        wasm = _wrap_wasm_custom_section("contractspecv0", spec)
        with tempfile.TemporaryDirectory() as tmp:
            base_root = Path(tmp) / "base"
            pr_root = Path(tmp) / "pr"
            base_meta = self._write_pkg(base_root, "invoice-escrow", "invoice_escrow", wasm)
            pr_meta = self._write_pkg(pr_root, "invoice-escrow", "invoice_escrow", wasm)
            with unittest.mock.patch.object(
                ABI_DIFF.subprocess,
                "check_output",
                side_effect=[json.dumps(base_meta), json.dumps(pr_meta)],
            ):
                base_specs = ABI_DIFF.load_workspace_specs(
                    base_root, base_root / "target", "wasm32-unknown-unknown"
                )
                pr_specs = ABI_DIFF.load_workspace_specs(
                    pr_root, pr_root / "target", "wasm32-unknown-unknown"
                )
        report, has_changes = ABI_DIFF.format_report(base_specs, pr_specs, "base-sha")
        self.assertFalse(has_changes)
        self.assertIn("| `invoice-escrow` | `invoice_escrow.wasm` |", report)
        self.assertIn("| +0/-0/0 | +0/-0/0 | unchanged |", report)
        self.assertIn("No public contract ABI changes detected.", report)

    def test_signature_and_type_changes_report_per_package_diff(self):
        base_spec = _xdr_fn("create_invoice", [("amount", 11)], 6) + _xdr_struct(
            "EscrowInvoice", [("total_amount", 11)]
        )
        pr_spec = _xdr_fn("create_invoice", [("amount", 10)], 6) + _xdr_struct(
            "EscrowInvoice", [("total_amount", 10)]
        )
        base_wasm = _wrap_wasm_custom_section("contractspecv0", base_spec)
        pr_wasm = _wrap_wasm_custom_section("contractspecv0", pr_spec)
        with tempfile.TemporaryDirectory() as tmp:
            base_root = Path(tmp) / "base"
            pr_root = Path(tmp) / "pr"
            base_meta = self._write_pkg(base_root, "invoice-escrow", "invoice_escrow", base_wasm)
            pr_meta = self._write_pkg(pr_root, "invoice-escrow", "invoice_escrow", pr_wasm)
            with unittest.mock.patch.object(
                ABI_DIFF.subprocess,
                "check_output",
                side_effect=[json.dumps(base_meta), json.dumps(pr_meta)],
            ):
                base_specs = ABI_DIFF.load_workspace_specs(
                    base_root, base_root / "target", "wasm32-unknown-unknown"
                )
                pr_specs = ABI_DIFF.load_workspace_specs(
                    pr_root, pr_root / "target", "wasm32-unknown-unknown"
                )
        report, has_changes = ABI_DIFF.format_report(base_specs, pr_specs, "base-sha")
        self.assertTrue(has_changes)
        self.assertIn("| +0/-0/1 | +0/-0/1 | changed |", report)
        self.assertIn("### `invoice-escrow` (`invoice_escrow.wasm`)", report)
        self.assertIn(
            "`~ method create_invoice`: `fn create_invoice(amount: i128) -> u64` -> `fn create_invoice(amount: u128) -> u64`",
            report,
        )
        self.assertIn(
            "`~ type EscrowInvoice`: `struct EscrowInvoice { total_amount: i128 }` -> `struct EscrowInvoice { total_amount: u128 }`",
            report,
        )


if __name__ == "__main__":
    unittest.main()
