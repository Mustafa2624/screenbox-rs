#!/usr/bin/env python3
"""Serve test fixtures over HTTP with byte-range support.

Streaming tests need a server that honours `Range:` requests, because that is what
libvlc uses to seek and to start playback before the whole file arrives.

Usage:
    python3 scripts/serve_fixtures.py                    # serve tests/fixtures/media on 127.0.0.1:8765
    python3 scripts/serve_fixtures.py --port 9000 --dir tests/fixtures/library
    python3 scripts/serve_fixtures.py --quiet --print-url   # machine-readable startup line for scripts

Endpoints:
    GET /<path>              file contents (supports single `Range: bytes=a-b` requests)
    GET /__health            "ok" — lets a test wait for readiness
    GET /__files             JSON list of served files with sizes

Exit codes: 0 on clean shutdown, 1 if the port cannot be bound.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RANGE_RE = re.compile(r"bytes=(\d*)-(\d*)$")


class RangeHandler(BaseHTTPRequestHandler):
    """Static file handler with RFC 7233 single-range support."""

    directory: Path = ROOT / "tests" / "fixtures" / "media"
    quiet: bool = False
    protocol_version = "HTTP/1.1"

    # -- helpers ---------------------------------------------------------
    def resolve(self, raw_path: str) -> Path | None:
        rel = raw_path.split("?", 1)[0].lstrip("/")
        if not rel:
            return None
        target = (self.directory / rel).resolve()
        # Refuse anything that escapes the served directory.
        if not str(target).startswith(str(self.directory.resolve())):
            return None
        return target if target.is_file() else None

    def log_message(self, fmt: str, *args) -> None:  # noqa: A003 - stdlib signature
        if not self.quiet:
            super().log_message(fmt, *args)

    def send_body(self, status: int, body: bytes, content_type: str, extra: dict[str, str] | None = None) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Accept-Ranges", "bytes")
        for key, value in (extra or {}).items():
            self.send_header(key, value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    # -- routes ----------------------------------------------------------
    def do_HEAD(self) -> None:  # noqa: N802 - stdlib naming
        self.do_GET()

    def do_GET(self) -> None:  # noqa: N802 - stdlib naming
        path = self.path.split("?", 1)[0]

        if path == "/__health":
            self.send_body(200, b"ok", "text/plain")
            return
        if path == "/__files":
            files = []
            for p in sorted(self.directory.rglob("*")):
                if p.is_file():
                    files.append({"path": str(p.relative_to(self.directory)), "size": p.stat().st_size})
            self.send_body(200, json.dumps(files).encode(), "application/json")
            return

        target = self.resolve(path)
        if target is None:
            self.send_body(404, b"not found", "text/plain")
            return

        size = target.stat().st_size
        content_type = self.guess_type(target)
        range_header = self.headers.get("Range")

        if range_header:
            match = RANGE_RE.match(range_header.strip())
            if not match:
                self.send_body(416, b"bad range", "text/plain", {"Content-Range": f"bytes */{size}"})
                return
            start_raw, end_raw = match.groups()
            if start_raw:
                start = int(start_raw)
                end = int(end_raw) if end_raw else size - 1
            else:
                # Suffix range: last N bytes.
                length = int(end_raw or 0)
                start = max(0, size - length)
                end = size - 1
            if start >= size or start > end:
                self.send_body(416, b"range not satisfiable", "text/plain", {"Content-Range": f"bytes */{size}"})
                return
            end = min(end, size - 1)
            with target.open("rb") as handle:
                handle.seek(start)
                chunk = handle.read(end - start + 1)
            self.send_body(
                206,
                chunk,
                content_type,
                {"Content-Range": f"bytes {start}-{end}/{size}"},
            )
            return

        with target.open("rb") as handle:
            body = handle.read()
        self.send_body(200, body, content_type)

    @staticmethod
    def guess_type(path: Path) -> str:
        suffix = path.suffix.lower()
        return {
            ".mp4": "video/mp4",
            ".mkv": "video/x-matroska",
            ".m4a": "audio/mp4",
            ".mp3": "audio/mpeg",
            ".flac": "audio/flac",
            ".ogg": "audio/ogg",
            ".m3u": "audio/x-mpegurl",
            ".m3u8": "application/vnd.apple.mpegurl",
            ".srt": "text/plain",
            ".ass": "text/plain",
            ".json": "application/json",
        }.get(suffix, "application/octet-stream")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--bind", default="127.0.0.1")
    parser.add_argument("--dir", default="tests/fixtures/media", help="directory to serve")
    parser.add_argument("--quiet", action="store_true")
    parser.add_argument(
        "--print-url",
        action="store_true",
        help="print only the base URL once listening (for scripts)",
    )
    args = parser.parse_args()

    directory = (ROOT / args.dir).resolve()
    if not directory.is_dir():
        print(f"serve_fixtures: no such directory: {directory}", file=sys.stderr)
        return 1

    RangeHandler.directory = directory
    RangeHandler.quiet = args.quiet

    try:
        server = ThreadingHTTPServer((args.bind, args.port), RangeHandler)
    except OSError as exc:
        print(f"serve_fixtures: cannot bind {args.bind}:{args.port}: {exc}", file=sys.stderr)
        return 1

    url = f"http://{args.bind}:{server.server_address[1]}"
    if args.print_url:
        print(url, flush=True)
    else:
        count = sum(1 for p in directory.rglob("*") if p.is_file())
        print(f"serving {count} files from {directory}")
        print(f"base url: {url}/  (health: {url}/__health, index: {url}/__files)")
        print("press Ctrl-C to stop")

    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nstopping", file=sys.stderr)
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
