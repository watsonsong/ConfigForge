# SPDX-License-Identifier: Apache-2.0
"""ConfigForge synchronous JSON, MessagePack and CFGB reader, Reader contract 1.0."""
from __future__ import annotations

import json
import math
import re
import struct
from dataclasses import dataclass as dataclass
from enum import Enum as Enum
from pathlib import Path
from typing import Any, Callable, Generic, Optional, Protocol, TypeVar

T = TypeVar("T")
K = TypeVar("K")
SUPPORTED_CONFIG_FORGE_READER_CONTRACT = "^1.0"


class ConfigError(ValueError):
    def __init__(self, kind: str, table: str, path: str, detail: str):
        self.code = "CF_RT_" + kind
        self.table = table
        self.path = path
        super().__init__(f"{self.code} {table} {path}: {detail}")


class Loader(Protocol):
    def open(self, table: str) -> Any: ...


@dataclass(frozen=True)
class Limits:
    max_file_bytes: int = 64 << 20
    max_rows: int = 1_000_000
    max_array_length: int = 1_000_000
    max_string_bytes: int = 16 << 20
    max_nesting_depth: int = 128
    max_messagepack_nodes: int = 4_194_304


class FileLoader:
    def __init__(self, root: str | Path, format: str = "json", *, limits: Limits = Limits()):
        if format not in ("json", "bin", "messagepack"):
            raise ConfigError("UNSUPPORTED", "", "", format)
        self.root = Path(root)
        self.format = format
        self.limits = limits

    def open(self, table: str) -> Any:
        if not table or any(c in table for c in "/\\:\0") or table in (".", ".."):
            raise ConfigError("INVALID_PATH", table, "", "invalid logical name")
        suffix = "msgpack" if self.format == "messagepack" else self.format
        filename = self.root / (table + "." + suffix)
        try:
            with filename.open("rb") as stream:
                raw = stream.read(self.limits.max_file_bytes + 1)
            if len(raw) > self.limits.max_file_bytes:
                raise ValueError("file exceeds byte limit")
            if self.format == "bin":
                return raw
            if self.format == "messagepack":
                return _MessagePack(table, raw, self.limits).decode()
            return json.loads(raw.decode("utf-8"))
        except ConfigError:
            raise
        except OSError as exc:
            raise ConfigError("IO", table, "", str(exc)) from exc
        except (ValueError, RecursionError) as exc:
            raise ConfigError("DECODE", table, "", str(exc)) from exc


_LIMITS = {
    "int": (1 - 2**53, 2**53 - 1),
    "i32": (-2**31, 2**31 - 1),
    "u32": (0, 2**32 - 1),
    "i64": (-2**63, 2**63 - 1),
    "u64": (0, 2**64 - 1),
}


class Reader:
    def __init__(self, loader: Loader, schema: dict, revisions: Optional[dict[str, int]] = None):
        self.loader = loader
        self.schema = schema
        self.revisions = revisions or {}
        self.limits = getattr(loader, "limits", Limits())

    def object(self, table: str, row: type[T]) -> T:
        data = self.loader.open(table)
        if isinstance(data, bytes):
            return _Binary(self, table, data).decode(row, False)
        return self._read(table, "", data, row)

    def rows(self, table: str, row: type[T]) -> tuple[T, ...]:
        data = self.loader.open(table)
        if isinstance(data, bytes):
            return _Binary(self, table, data).decode(row, True)
        if not isinstance(data, dict) or not isinstance(data.get("rows"), list):
            raise ConfigError("DECODE", table, "rows", "expected collection")
        if len(data["rows"]) > self.limits.max_rows:
            raise ConfigError("DECODE", table, "rows", "row limit")
        meta = data.get("meta")
        if not isinstance(meta, dict) or meta.get("name") != table:
            raise ConfigError("SCHEMA_MISMATCH", table, "meta.name", "wrong table")
        return tuple(self._read(table, f"rows[{i}]", r, row)
                     for i, r in enumerate(data["rows"]))

    def _read(self, table: str, path: str, value: Any, kind: Any, depth: int = 0) -> Any:
        if depth > self.limits.max_nesting_depth:
            raise ConfigError("DECODE", table, path, "depth limit")
        if isinstance(value, str) and len(value.encode("utf-8")) > self.limits.max_string_bytes:
            raise ConfigError("DECODE", table, path, "string limit")
        if isinstance(kind, list):
            if not isinstance(value, list):
                raise ConfigError("TYPE_MISMATCH", table, path, "expected array")
            if len(value) > self.limits.max_array_length:
                raise ConfigError("DECODE", table, path, "list limit")
            return tuple(self._read(table, f"{path}[{i}]", v, kind[0], depth + 1)
                         for i, v in enumerate(value))
        if isinstance(kind, type) and issubclass(kind, Enum):
            try:
                return kind(value)
            except ValueError as exc:
                raise ConfigError("DECODE", table, path, "unknown enum") from exc
        if isinstance(kind, (tuple, type)):
            if not isinstance(value, dict):
                raise ConfigError("TYPE_MISMATCH", table, path, "expected record")
            args: dict[str, Any] = {}
            specs = ([(c, c, kind[0], True) for c in kind[1:]]
                     if isinstance(kind, tuple) else self.schema[kind])
            for raw, attr, spec, required in specs:
                field = f"{path}.{raw}" if path else raw
                child = value.get(raw)
                if child is None and required:
                    raise ConfigError("NOT_FOUND", table, field, "missing required field")
                # Integer vectors use the exporter’s shared floating-point component format.
                if isinstance(kind, tuple) and spec == "i32" and isinstance(child, float) and child.is_integer():
                    child = int(child)
                args[attr] = None if child is None else self._read(table, field, child, spec, depth + 1)
            return tuple(args.values()) if isinstance(kind, tuple) else kind(**args)
        if kind == "text" and isinstance(value, str):
            return value
        if kind == "boolean":
            if type(value) is bool:
                return value
            if type(value) in (str, int) and value in ("true", "false", "1", "0", 1, 0):
                return value in ("true", "1", 1)
            raise ConfigError("DECODE", table, path, "invalid bool")
        if kind in _LIMITS and type(value) in (int, str):
            lo, hi = _LIMITS[kind]
            if re.fullmatch(r"[+-]?[0-9]{1,20}", str(value)) and lo <= int(value) <= hi:
                return int(value)
            raise ConfigError("DECODE", table, path, f"invalid {kind}")
        if kind == "number" and type(value) in (str, float, int):
            try:
                result = float(value)
            except (ValueError, OverflowError) as exc:
                raise ConfigError("DECODE", table, path, "invalid number") from exc
            if math.isfinite(result):
                return result
            raise ConfigError("TYPE_MISMATCH", table, path, "expected finite float")
        raise ConfigError("TYPE_MISMATCH", table, path, f"expected {kind}")


class Table(Generic[T]):
    _indexes: list[tuple[str, list[str], bool]]

    def __init__(self, table: str, rows: tuple[T, ...]):
        self._rows = rows
        self._maps: dict[str, tuple[dict, bool]] = {}
        for name, fields, unique in self._indexes:
            mapping: dict = {}
            for i, row in enumerate(rows):
                key = tuple((type(v), v) for v in (getattr(row, f) for f in fields))
                if any(v is None for _, v in key):
                    continue
                if unique:
                    if key in mapping:
                        raise ConfigError("DECODE", table, f"rows[{i}]", f"duplicate {name}")
                    mapping[key] = row
                else:
                    mapping.setdefault(key, []).append(row)
            self._maps[name] = mapping, unique

    def _lookup(self, name: str, keys: tuple) -> Any:
        mapping, unique = self._maps[name]
        key = tuple((type(v), v) for v in keys)
        return mapping.get(key) if unique else tuple(mapping.get(key, ()))


def link_many(find: Callable[[K], Optional[T]], keys: tuple[K, ...]) -> Optional[tuple[T, ...]]:
    result = []
    for key in keys:
        row = find(key)
        if row is None:
            return None
        result.append(row)
    return tuple(result)


class _Binary:
    """A cursor belongs to a single open. Only decoded records escape."""
    def __init__(self, reader: Reader, table: str, data: bytes):
        self.reader = reader
        self.table = table
        self.data = data
        self.pos = 0
        self.limits = reader.limits
        if len(data) > self.limits.max_file_bytes:
            raise ConfigError("DECODE", table, "", "file limit")
        magic, version, size, revision = struct.unpack("<4sHHQ", self.take(16, "header"))
        if magic != b"CFGB":
            raise ConfigError("DECODE", table, "header", "bad magic")
        if (version, size, revision) != (1, 16, reader.revisions.get(table)):
            raise ConfigError("SCHEMA_MISMATCH", table, "header", "wrong version or layout")

    def take(self, size: int, path: str) -> bytes:
        start = self.pos
        self.pos += size
        if self.pos > len(self.data):
            raise ConfigError("DECODE", self.table, path, "truncated input")
        return self.data[start:self.pos]

    def uint(self, path: str, limit: int = 2**64 - 1) -> int:
        result = 0
        for shift in range(0, 64, 7):
            byte = self.take(1, path)[0]
            result |= (byte & 127) << shift
            if byte < 128:
                if result <= limit:
                    return result
                break
        raise ConfigError("DECODE", self.table, path, "overflow or excessive length")

    def decode(self, row: type, collection: bool) -> Any:
        if collection:
            count = self.uint("rows", self.limits.max_rows)
            value = tuple(self.read(row, f"rows[{i}]", 0) for i in range(count))
        else:
            value = self.read(row, "", 0)
        if self.pos != len(self.data):
            raise ConfigError("DECODE", self.table, "", "trailing bytes")
        return value

    def read(self, kind: Any, path: str, depth: int) -> Any:
        if depth > self.limits.max_nesting_depth:
            raise ConfigError("DECODE", self.table, path, "depth limit")
        if isinstance(kind, list):
            count = self.uint(path, self.limits.max_array_length)
            return tuple(self.read(kind[0], f"{path}[{i}]", depth + 1) for i in range(count))
        if isinstance(kind, tuple):
            values = []
            for name in kind[1:]:
                field = f"{path}.{name}"
                component = self.read("number", field, depth + 1)
                if kind[0] == "i32":
                    if not component.is_integer() or not -(2**31) <= component < 2**31:
                        raise ConfigError("TYPE_MISMATCH", self.table, field, "invalid component")
                    component = int(component)
                values.append(component)
            return tuple(values)
        if isinstance(kind, type):
            if issubclass(kind, Enum):
                variants = tuple(kind)
                return variants[self.uint(path, len(variants) - 1)]
            specs = self.reader.schema[kind]
            slots = sum(not spec[3] for spec in specs)
            bitmap = self.take((slots + 7) // 8, path)
            slot = 0
            args: dict[str, Any] = {}
            for raw, attr, spec, required in specs:
                if not required:
                    present = bitmap[slot // 8] & (1 << (slot % 8))
                    slot += 1
                    if not present:
                        args[attr] = None
                        continue
                field = f"{path}.{raw}" if path else raw
                args[attr] = self.read(spec, field, depth + 1)
            return kind(**args)
        if kind == "boolean":
            flag = self.take(1, path)[0]
            if flag > 1:
                raise ConfigError("DECODE", self.table, path, "invalid bool")
            return bool(flag)
        if kind == "number":
            value = struct.unpack("<d", self.take(8, path))[0]
            if not math.isfinite(value):
                raise ConfigError("TYPE_MISMATCH", self.table, path, "non-finite float")
            return value
        if kind in ("i32", "u32", "int"):
            encoded = self.uint(path)
            number = (encoded >> 1) ^ -(encoded & 1)
            lo, hi = _LIMITS[kind]
            if lo <= number <= hi:
                return number
            raise ConfigError("DECODE", self.table, path, "integer overflow")
        size = self.uint(path, self.limits.max_string_bytes)
        try:
            text = self.take(size, path).decode("utf-8")
        except UnicodeDecodeError as exc:
            raise ConfigError("DECODE", self.table, path, "invalid UTF-8") from exc
        if kind == "text":
            return text
        return self.reader._read(self.table, path, text, kind)


class _MessagePack:
    """Decode the named wire subset emitted by ConfigForge into Reader values."""

    def __init__(self, table: str, data: bytes, limits: Limits):
        self.table = table
        self.data = data
        self.pos = 0
        self.limits = limits
        self.remaining = limits.max_messagepack_nodes

    def decode(self) -> Any:
        result = self.read("", 0)
        if self.pos != len(self.data):
            raise ConfigError("DECODE", self.table, "", "trailing MessagePack bytes")
        return result

    def take(self, size: int, path: str) -> bytes:
        start = self.pos
        self.pos += size
        if self.pos > len(self.data):
            raise ConfigError("DECODE", self.table, path, "truncated MessagePack")
        return self.data[start:self.pos]

    def length(self, width: int, path: str) -> int:
        return int.from_bytes(self.take(width, path), "big")

    def read(self, path: str, depth: int, *, key: bool = False) -> Any:
        if depth > self.limits.max_nesting_depth or self.remaining <= 0:
            raise ConfigError("DECODE", self.table, path, "MessagePack depth or node limit")
        self.remaining -= 1
        tag = self.take(1, path)[0]
        if 0xa0 <= tag <= 0xbf or 0xd9 <= tag <= 0xdb:
            size = tag & 31 if tag <= 0xbf else self.length(1 << (tag - 0xd9), path)
            if size > self.limits.max_string_bytes:
                raise ConfigError("DECODE", self.table, path, "string limit")
            try:
                return self.take(size, path).decode("utf-8")
            except UnicodeDecodeError as exc:
                raise ConfigError("DECODE", self.table, path, "invalid UTF-8") from exc
        if key:
            raise ConfigError("UNSUPPORTED", self.table, path, "unsupported non-string map key")
        if 0xc4 <= tag <= 0xc9 or 0xd4 <= tag <= 0xd8:
            raise ConfigError("UNSUPPORTED", self.table, path, "unsupported binary/ext value")
        if tag == 0xcb:
            number = struct.unpack(">d", self.take(8, path))[0]
            if not math.isfinite(number):
                raise ConfigError("TYPE_MISMATCH", self.table, path, "non-finite float")
            return number
        if 0x80 <= tag <= 0x9f:
            is_map = tag < 0x90
            count = tag & 15
        elif 0xdc <= tag <= 0xdf:
            is_map = tag >= 0xde
            count = self.length(2 if tag % 2 == 0 else 4, path)
        else:
            raise ConfigError("UNSUPPORTED", self.table, path, f"unsupported MessagePack tag {tag:#x}")

        # A map consumes at least two markers per entry. Never allocate from a
        # claimed size before checking the remaining payload and node budget.
        need = count * 2 if is_map else count
        if need > min(self.remaining, len(self.data) - self.pos):
            raise ConfigError("DECODE", self.table, path, "invalid container length")
        if not is_map:
            maximum = self.limits.max_rows if depth == 1 and path == "rows" else self.limits.max_array_length
            if count > maximum:
                raise ConfigError("DECODE", self.table, path, "array length limit")
            return [self.read(f"{path}[{i}]", depth + 1) for i in range(count)]
        fields: dict[str, Any] = {}
        for _ in range(count):
            name = self.read(path, depth + 1, key=True)
            child = f"{path}.{name}" if path else name
            if name in fields:
                raise ConfigError("DECODE", self.table, child, "duplicate MessagePack key")
            fields[name] = self.read(child, depth + 1)
        return fields
