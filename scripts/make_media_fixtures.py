#!/usr/bin/env python3
"""Generate the tracked media fixtures used by `screenbox-media` tests (P2-B3).

These live under `crates/screenbox-media/tests/fixtures/` and are committed, because CI does not run
`scripts/make_fixtures.py` (the root `tests/fixtures/` tree is git-ignored and regenerated for the E2E harness).

Everything is produced by ffmpeg from lavfi sources, so output is reproducible and there are no downloaded blobs.
The set is deliberately tiny (a few KB each) — these files exist to exercise tag parsing, container properties and
thumbnail extraction, not playback.

Layout:

    music/track.{mp3,flac,ogg,m4a}      tags + 5 s of tone
    music/art.{mp3,flac,m4a}            one embedded 96x96 PNG cover each
    music/untagged.mp3                  no tags at all (title-fallback test)
    video/clip.mp4                      96x64 H.264/AAC, 1 s
    video/clip.mkv                      same, Matroska
    video/clip.webm                     same, VP9/Opus
    video/portrait.mp4                  64x96 with a 90-degree display matrix (rotation test)
    broken/not-media.mp4                junk bytes with a media extension
    broken/truncated.mp4                the first bytes of clip.mp4 only
    broken/empty.mkv                    zero bytes

Usage:
    python3 scripts/make_media_fixtures.py [--force]

Exit codes: 0 success, 1 ffmpeg missing or a generation step failed.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "crates" / "screenbox-media" / "tests" / "fixtures"

MUSIC = FIXTURES / "music"
VIDEO = FIXTURES / "video"
BROKEN = FIXTURES / "broken"

# ffmpeg metadata keys, identical to scripts/make_fixtures.py so the two fixture sets describe the same song.
TAGS = [
    ("title", "Fixture Song"),
    ("artist", "Screenbox Test Artist"),
    ("album", "Test Album"),
    ("album_artist", "Screenbox Test Artist"),
    ("genre", "Test"),
    ("date", "2026"),
    ("track", "3"),
    ("disc", "1"),
    ("composer", "Test Composer"),
]


def run(cmd: list[str]) -> None:
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(
            f"command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stderr[-2000:]}"
        )


def ffmpeg(*args: str) -> None:
    run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args])


def needs_build(path: Path, force: bool) -> bool:
    if force or not path.exists():
        return True
    print(f"  skip (exists): {path.relative_to(ROOT)}")
    return False


def make_music(force: bool) -> None:
    MUSIC.mkdir(parents=True, exist_ok=True)
    targets = [
        ("track.mp3", ["-c:a", "libmp3lame", "-b:a", "64k"]),
        ("track.flac", ["-c:a", "flac"]),
        ("track.ogg", ["-c:a", "libvorbis", "-q:a", "1"]),
        ("track.m4a", ["-c:a", "aac", "-b:a", "64k"]),
    ]
    for name, codec in targets:
        out = MUSIC / name
        if not needs_build(out, force):
            continue
        print(f"  building {out.relative_to(ROOT)}")
        meta: list[str] = []
        for key, value in TAGS:
            meta += ["-metadata", f"{key}={value}"]
        ffmpeg("-f", "lavfi", "-i", "sine=frequency=440:duration=5", *codec, *meta, str(out))

    untagged = MUSIC / "untagged.mp3"
    if needs_build(untagged, force):
        print(f"  building {untagged.relative_to(ROOT)}")
        ffmpeg(
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-c:a", "libmp3lame", "-b:a", "64k", "-map_metadata", "-1",
            "-fflags", "+bitexact", "-flags:a", "+bitexact", str(untagged),
        )


def make_art(force: bool) -> None:
    MUSIC.mkdir(parents=True, exist_ok=True)
    cover = MUSIC / "cover.png"
    if needs_build(cover, force):
        print(f"  building {cover.relative_to(ROOT)}")
        ffmpeg("-f", "lavfi", "-i", "color=c=red:s=96x96:d=1", "-frames:v", "1", str(cover))

    # Each container spells "this is the cover" differently; these flags are what ffmpeg needs per format.
    for name, codec in (
        ("art.mp3", ["-c:a", "libmp3lame", "-b:a", "64k", "-id3v2_version", "3"]),
        ("art.flac", ["-c:a", "flac"]),
        ("art.m4a", ["-c:a", "aac", "-b:a", "64k"]),
    ):
        out = MUSIC / name
        if not needs_build(out, force):
            continue
        print(f"  building {out.relative_to(ROOT)}")
        ffmpeg(
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-i", str(cover),
            "-map", "0:a", "-map", "1:v",
            *codec,
            "-c:v", "copy",
            "-disposition:v", "attached_pic",
            "-metadata", "title=Art Song",
            "-metadata", "artist=Art Artist",
            str(out),
        )
        if name == "art.mp3":
            # ID3v2.3 needs the picture frame labelled, otherwise it lands as a plain video stream.
            tagged = out.with_suffix(".tagged.mp3")
            shutil.move(out, tagged)
            ffmpeg(
                "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
                "-i", str(cover),
                "-map", "0:a", "-map", "1:v",
                "-c:a", "libmp3lame", "-b:a", "64k", "-c:v", "copy",
                "-id3v2_version", "3",
                "-metadata", "title=Art Song",
                "-metadata", "artist=Art Artist",
                "-metadata:s:v", "title=Album cover",
                "-metadata:s:v", "comment=Cover (front)",
                str(out),
            )
            tagged.unlink(missing_ok=True)


def make_video(force: bool) -> None:
    VIDEO.mkdir(parents=True, exist_ok=True)
    source = [
        "-f", "lavfi", "-i", "testsrc2=size=96x64:rate=10:duration=1",
        "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
    ]
    targets = [
        ("clip.mp4", ["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                      "-c:a", "aac", "-b:a", "32k", "-movflags", "+faststart"]),
        ("clip.mkv", ["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                      "-c:a", "aac", "-b:a", "32k"]),
        ("clip.webm", ["-c:v", "libvpx-vp9", "-b:v", "100k", "-c:a", "libopus", "-b:a", "32k"]),
    ]
    for name, codec in targets:
        out = VIDEO / name
        if not needs_build(out, force):
            continue
        print(f"  building {out.relative_to(ROOT)}")
        ffmpeg(*source, *codec, str(out))

    # Portrait: stored landscape frames plus a 90-degree display matrix, the way a phone records video.
    # ffmpeg 7+ moved rotation to the `-display_rotation` input option; `-metadata:s:v:0 rotate=90` is silently
    # dropped by the mp4 muxer, so produce a plain clip first and remux it with the rotation.
    portrait = VIDEO / "portrait.mp4"
    if needs_build(portrait, force):
        print(f"  building {portrait.relative_to(ROOT)}")
        plain = VIDEO / ".portrait-plain.mp4"
        ffmpeg(*source, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
              "-c:a", "aac", "-b:a", "32k", str(plain))
        ffmpeg("-display_rotation", "90", "-i", str(plain), "-c", "copy", str(portrait))
        plain.unlink(missing_ok=True)


def make_broken(force: bool) -> None:
    BROKEN.mkdir(parents=True, exist_ok=True)

    junk = BROKEN / "not-media.mp4"
    if needs_build(junk, force):
        print(f"  building {junk.relative_to(ROOT)}")
        junk.write_bytes(b"this is not a media file\n" * 100)

    truncated = BROKEN / "truncated.mp4"
    if needs_build(truncated, force):
        print(f"  building {truncated.relative_to(ROOT)}")
        data = (VIDEO / "clip.mp4").read_bytes()
        truncated.write_bytes(data[: len(data) // 20])

    empty = BROKEN / "empty.mkv"
    if needs_build(empty, force):
        print(f"  building {empty.relative_to(ROOT)}")
        empty.write_bytes(b"")


GROUPS = {
    "music": make_music,
    "art": make_art,
    "video": make_video,
    "broken": make_broken,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--only", choices=[*GROUPS, "all"], default="all", help="generate a single group")
    parser.add_argument("--force", action="store_true", help="regenerate files that already exist")
    args = parser.parse_args()

    if shutil.which("ffmpeg") is None:
        print("ffmpeg not found on PATH", file=sys.stderr)
        return 1

    groups = GROUPS.values() if args.only == "all" else [GROUPS[args.only]]
    try:
        for group in groups:
            group(args.force)
    except RuntimeError as error:
        print(error, file=sys.stderr)
        return 1

    total = sum(path.stat().st_size for path in FIXTURES.rglob("*") if path.is_file())
    print(f"fixtures ready: {total} bytes under {FIXTURES.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
