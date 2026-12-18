#!/usr/bin/env python3
"""Compare Soroban contract public ABIs (contractspecv0) against a PR base."""

import argparse
import json
import struct
import subprocess
from dataclasses import dataclass
from pathlib import Path

TYPE_NAMES = {
    0: "Val",
    1: "bool",
    2: "()",
    3: "Error",
    4: "u32",
    5: "i32",
    6: "u64",
    7: "i64",
    8: "Timepoint",
    9: "Duration",
    10: "u128",
    11: "i128",
    12: "u256",
    13: "i256",
    14: "Bytes",
    16: "String",
    17: "Symbol",
    19: "Address",
    20: "MuxedAddress",
}


class XdrReader:
    """Minimal big-endian XDR cursor for Soroban contractspecv0 entries."""

    def __init__(self, data: bytes) -> None:
        self.data = data
        self.offset = 0

    def remaining(self) -> int:
        return len(self.data) - self.offset

    def read_u32(self) -> int:
        if self.offset + 4 > len(self.data):
            raise ValueError("Unexpected EOF reading XDR u32")
        val = struct.unpack_from(">I", self.data, self.offset)[0]
        self.offset += 4
        return val

    def read_string(self) -> str:
        length = self.read_u32()
        padded = (length + 3) & ~3
        if self.offset + padded > len(self.data):
            raise ValueError("Unexpected EOF reading XDR string")
        raw = self.data[self.offset : self.offset + length]
        self.offset += padded
        return raw.decode("utf-8", errors="replace")

    def read_vec(self, item_fn):
        count = self.read_u32()
        return [item_fn() for _ in range(count)]


def _read_uleb128(data: bytes, offset: int) -> tuple[int, int]:
    value = 0
    shift = 0
    while True:
        if offset >= len(data):
            raise ValueError("Unexpected EOF reading LEB128")
        byte = data[offset]
        offset += 1
        value |= (byte & 0x7F) << shift
        if (byte & 0x80) == 0:
            return value, offset
        shift += 7


def extract_contract_spec_bytes(wasm_bytes: bytes) -> bytes:
    """Extract concatenated `contractspecv0` custom section payloads from a WASM binary."""
    if len(wasm_bytes) < 8 or wasm_bytes[:4] != b"\x00asm":
        raise ValueError("Invalid WASM magic header")
    offset = 8
    chunks = []
    while offset < len(wasm_bytes):
        section_id = wasm_bytes[offset]
        offset += 1
        section_len, offset = _read_uleb128(wasm_bytes, offset)
        section_end = offset + section_len
        if section_end > len(wasm_bytes):
            raise ValueError("Truncated WASM section")
        if section_id == 0:
            name_len, name_start = _read_uleb128(wasm_bytes, offset)
            name_end = name_start + name_len
            if name_end > section_end:
                raise ValueError("Truncated WASM custom section name")
            name = wasm_bytes[name_start:name_end].decode("utf-8", errors="replace")
            if name == "contractspecv0":
                chunks.append(wasm_bytes[name_end:section_end])
        offset = section_end
    return b"".join(chunks)


def _decode_type(r: XdrReader) -> str:
    tag = r.read_u32()
    if tag in TYPE_NAMES:
        return TYPE_NAMES[tag]
    if tag == 1000:
        return f"Option<{_decode_type(r)}>"
    if tag == 1001:
        ok_t = _decode_type(r)
        err_t = _decode_type(r)
        return f"Result<{ok_t}, {err_t}>"
    if tag == 1002:
        return f"Vec<{_decode_type(r)}>"
    if tag == 1004:
        k_t = _decode_type(r)
        v_t = _decode_type(r)
        return f"Map<{k_t}, {v_t}>"
    if tag == 1005:
        elems = r.read_vec(lambda: _decode_type(r))
        return f"({', '.join(elems)})"
    if tag == 1006:
        n = r.read_u32()
        return f"BytesN<{n}>"
    if tag == 2000:
        return r.read_string()
    raise ValueError(f"Unsupported ScSpecTypeDef tag: {tag}")


@dataclass(frozen=True)
class ContractSpec:
    methods: dict[str, str]
    types: dict[str, str]


def parse_contract_spec(spec_bytes: bytes) -> ContractSpec:
    """Decode `contractspecv0` XDR entries into canonical method and type signatures."""
    r = XdrReader(spec_bytes)
    methods: dict[str, str] = {}
    types: dict[str, str] = {}

    while r.remaining() > 0:
        entry_type = r.read_u32()
        if entry_type == 0:
            # SC_SPEC_ENTRY_FUNCTION_V0
            _doc = r.read_string()
            name = r.read_string()
            inputs = r.read_vec(
                lambda: (r.read_string(), r.read_string(), _decode_type(r))
            )
            outputs = r.read_vec(lambda: _decode_type(r))
            params = ", ".join(f"{arg_name}: {arg_ty}" for _, arg_name, arg_ty in inputs)
            ret = outputs[0] if len(outputs) == 1 else (
                f"({', '.join(outputs)})" if outputs else "()"
            )
            methods[name] = f"fn {name}({params}) -> {ret}"
        elif entry_type == 1:
            # SC_SPEC_ENTRY_UDT_STRUCT_V0
            _doc = r.read_string()
            _lib = r.read_string()
            name = r.read_string()
            fields = r.read_vec(
                lambda: (r.read_string(), r.read_string(), _decode_type(r))
            )
            field_str = ", ".join(f"{fname}: {fty}" for _, fname, fty in fields)
            types[name] = f"struct {name} {{ {field_str} }}"
        elif entry_type == 2:
            # SC_SPEC_ENTRY_UDT_UNION_V0
            _doc = r.read_string()
            _lib = r.read_string()
            name = r.read_string()

            def _read_case():
                case_type = r.read_u32()
                _cdoc = r.read_string()
                cname = r.read_string()
                if case_type == 0:
                    return cname
                if case_type == 1:
                    tys = r.read_vec(lambda: _decode_type(r))
                    return f"{cname}({', '.join(tys)})"
                raise ValueError(f"Unsupported UDT union case type: {case_type}")

            cases = r.read_vec(_read_case)
            types[name] = f"enum {name} {{ {', '.join(cases)} }}"
        elif entry_type == 3:
            # SC_SPEC_ENTRY_UDT_ENUM_V0
            _doc = r.read_string()
            _lib = r.read_string()
            name = r.read_string()
            cases = r.read_vec(lambda: (r.read_string(), r.read_string(), r.read_u32()))
            case_str = ", ".join(f"{cname} = {cval}" for _, cname, cval in cases)
            types[name] = f"enum {name} {{ {case_str} }}"
        elif entry_type == 4:
            # SC_SPEC_ENTRY_UDT_ERROR_ENUM_V0
            _doc = r.read_string()
            _lib = r.read_string()
            name = r.read_string()
            cases = r.read_vec(lambda: (r.read_string(), r.read_string(), r.read_u32()))
            case_str = ", ".join(f"{cname} = {cval}" for _, cname, cval in cases)
            types[name] = f"error_enum {name} {{ {case_str} }}"
        elif entry_type == 5:
            # SC_SPEC_ENTRY_EVENT_V0
            _doc = r.read_string()
            _lib = r.read_string()
            name = r.read_string()
            prefix_topics = r.read_vec(lambda: r.read_string())
            params = r.read_vec(
                lambda: (r.read_string(), r.read_string(), _decode_type(r), r.read_u32())
            )
            data_format = r.read_u32()
            param_str = ", ".join(
                f"{pname}@loc{loc}: {pty}" for _, pname, pty, loc in params
            )
            types[f"event::{name}"] = (
                f"event {name}(topics={prefix_topics}, format={data_format}) {{ {param_str} }}"
            )
        else:
            raise ValueError(f"Unsupported ScSpecEntry discriminant: {entry_type}")

    return ContractSpec(methods=methods, types=types)


def load_workspace_specs(root: Path, target_dir: Path, target: str) -> dict[tuple[str, str, str], ContractSpec]:
    """Load `ContractSpec` for every cdylib package in the Cargo workspace."""
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=root
        )
    )
    members = set(metadata["workspace_members"])
    result: dict[tuple[str, str, str], ContractSpec] = {}
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        for artifact in package["targets"]:
            if "cdylib" in artifact["crate_types"]:
                wasm_path = target_dir / target / "release" / (artifact["name"] + ".wasm")
                spec_bytes = extract_contract_spec_bytes(wasm_path.read_bytes())
                result[(package["name"], artifact["name"], target)] = parse_contract_spec(
                    spec_bytes
                )
    return result


def _diff_mapping(before: dict[str, str], after: dict[str, str]):
    added = sorted(k for k in after.keys() - before.keys())
    removed = sorted(k for k in before.keys() - after.keys())
    changed = sorted(
        k for k in before.keys() & after.keys() if before[k] != after[k]
    )
    return added, removed, changed


def format_report(
    baseline: dict[tuple[str, str, str], ContractSpec],
    current: dict[tuple[str, str, str], ContractSpec],
    baseline_sha: str,
) -> tuple[str, bool]:
    """Build a deterministic Markdown ABI diff report and return `(markdown, has_changes)`."""
    lines = [
        "## Public Contract ABI Diff Report",
        "",
        f"Baseline: `{baseline_sha}` (PR base), extracted from `contractspecv0` WASM custom sections.",
        "",
        "| Package | Artifact | Build target | Methods (+/-/Δ) | Types (+/-/Δ) | Status |",
        "|---|---|---|---:|---:|---|",
    ]
    details: list[str] = []
    has_changes = False

    for key in sorted(baseline.keys() | current.keys()):
        package, artifact, target = key
        before = baseline.get(key)
        after = current.get(key)
        if before is None:
            has_changes = True
            assert after is not None
            m_counts = f"+{len(after.methods)}/-0/0"
            t_counts = f"+{len(after.types)}/-0/0"
            status = "added"
            details.append(f"### `{package}` (`{artifact}.wasm`) — added")
            for name in sorted(after.methods):
                details.append(f"- `+ method {name}`: `{after.methods[name]}`")
            for name in sorted(after.types):
                details.append(f"- `+ type {name}`: `{after.types[name]}`")
            details.append("")
        elif after is None:
            has_changes = True
            m_counts = f"+0/-{len(before.methods)}/0"
            t_counts = f"+0/-{len(before.types)}/0"
            status = "removed"
            details.append(f"### `{package}` (`{artifact}.wasm`) — removed")
            for name in sorted(before.methods):
                details.append(f"- `- method {name}`: `{before.methods[name]}`")
            for name in sorted(before.types):
                details.append(f"- `- type {name}`: `{before.types[name]}`")
            details.append("")
        else:
            m_add, m_rem, m_chg = _diff_mapping(before.methods, after.methods)
            t_add, t_rem, t_chg = _diff_mapping(before.types, after.types)
            m_counts = f"+{len(m_add)}/-{len(m_rem)}/{len(m_chg)}"
            t_counts = f"+{len(t_add)}/-{len(t_rem)}/{len(t_chg)}"
            pkg_changed = any((m_add, m_rem, m_chg, t_add, t_rem, t_chg))
            status = "changed" if pkg_changed else "unchanged"
            if pkg_changed:
                has_changes = True
                details.append(f"### `{package}` (`{artifact}.wasm`)")
                for name in m_add:
                    details.append(f"- `+ method {name}`: `{after.methods[name]}`")
                for name in m_rem:
                    details.append(f"- `- method {name}`: `{before.methods[name]}`")
                for name in m_chg:
                    details.append(
                        f"- `~ method {name}`: `{before.methods[name]}` -> `{after.methods[name]}`"
                    )
                for name in t_add:
                    details.append(f"- `+ type {name}`: `{after.types[name]}`")
                for name in t_rem:
                    details.append(f"- `- type {name}`: `{before.types[name]}`")
                for name in t_chg:
                    details.append(
                        f"- `~ type {name}`: `{before.types[name]}` -> `{after.types[name]}`"
                    )
                details.append("")

        lines.append(
            f"| `{package}` | `{artifact}.wasm` | `{target}` | {m_counts} | {t_counts} | {status} |"
        )

    lines.append("")
    if details:
        lines.extend(details)
    else:
        lines.append("No public contract ABI changes detected.")
        lines.append("")

    return "\n".join(lines), has_changes


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline-root", type=Path, required=True)
    parser.add_argument("--baseline-target-dir", type=Path, required=True)
    parser.add_argument("--baseline-sha", required=True)
    parser.add_argument("--target", default="wasm32v1-none")
    parser.add_argument("--target-dir", type=Path, default=Path("target"))
    parser.add_argument("--fail-on-change", action="store_true")
    args = parser.parse_args()

    baseline = load_workspace_specs(
        args.baseline_root, args.baseline_target_dir, args.target
    )
    current = load_workspace_specs(Path.cwd(), args.target_dir, args.target)
    report_md, has_changes = format_report(baseline, current, args.baseline_sha)
    print(report_md, end="")
    if args.fail_on_change and has_changes:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
