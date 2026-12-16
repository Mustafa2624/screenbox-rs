#!/usr/bin/env python3
"""Generate deterministic media fixtures for Screenbox tests.

Every fixture is produced from ffmpeg lavfi sources, so the output is reproducible
(no downloads, no binary blobs in git). Files are written under tests/fixtures/:

    tests/fixtures/media/      individual files (video, audio, subtitles, playlists)
    tests/fixtures/library/    nested tree used by library-scan tests
    tests/fixtures/broken/     deliberately corrupt files

Usage:
    python3 scripts/make_fixtures.py                 # core set (~20 MB)
    python3 scripts/make_fixtures.py --big           # also a 4K 5 s clip (~40 MB)
    python3 scripts/make_fixtures.py --only video    # video|audio|subs|playlists|library|broken|all
    python3 scripts/make_fixtures.py --force         # regenerate existing files

Exit codes: 0 success, 1 ffmpeg missing or a generation step failed.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "tests" / "fixtures"
MEDIA = FIXTURES / "media"
LIBRARY = FIXTURES / "library"
BROKEN = FIXTURES / "broken"

# Deterministic colour+timecode source: the burned-in counter lets E2E screenshots
# assert that the *right* frame is on screen (seek tests), not just that pixels exist.
def video_src(seconds: int, size: str = "320x240", rate: int = 30) -> str:
    return (
        f"testsrc2=size={size}:rate={rate}:duration={seconds},"
        f"drawtext=text='%{{pts\\:hms}}':x=8:y=8:fontsize=20:fontcolor=white:box=1:boxcolor=black@0.6"
    )


def audio_src(seconds: int, freq: int = 440) -> str:
    return f"sine=frequency={freq}:duration={seconds}"


def run(cmd: list[str]) -> None:
    """Run a command, raising with captured stderr on failure."""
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


# --------------------------------------------------------------------------- video

def make_video(force: bool) -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)

    # Primary H.264/AAC clip with burned timecode, 12 s.
    mp4 = MEDIA / "clip-h264-aac.mp4"
    if needs_build(mp4, force):
        print(f"  building {mp4.relative_to(ROOT)}")
        ffmpeg(
            "-f", "lavfi", "-i", video_src(12),
            "-f", "lavfi", "-i", audio_src(12),
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "30",
            "-c:a", "aac", "-b:a", "96k", "-shortest", "-movflags", "+faststart",
            str(mp4),
        )

    # MKV: 2 audio tracks, 2 subtitle tracks, chapters. The workhorse for
    # track-selection and chapter tests.
    mkv = MEDIA / "clip-multitrack.mkv"
    if needs_build(mkv, force):
        print(f"  building {mkv.relative_to(ROOT)}")
        srt1 = MEDIA / "sub-en.srt"
        srt2 = MEDIA / "sub-fr.srt"
        write_srt(srt1, "English subtitle line")
        write_srt(srt2, "Sous-titre francais")
        chap = MEDIA / "chapters.txt"
        chap.write_text(
            ";FFMETADATA1\n"
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=4000\ntitle=Chapter One\n"
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART=4000\nEND=8000\ntitle=Chapter Two\n"
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART=8000\nEND=12000\ntitle=Chapter Three\n",
            encoding="utf-8",
        )
        ffmpeg(
            "-f", "lavfi", "-i", video_src(12),
            "-f", "lavfi", "-i", audio_src(12, 440),
            "-f", "lavfi", "-i", audio_src(12, 880),
            "-i", str(srt1), "-i", str(srt2), "-i", str(chap),
            "-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:s", "-map", "4:s", "-map_metadata", "5",
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-b:a", "96k",
            "-c:s", "srt",
            "-metadata:s:a:0", "language=eng", "-metadata:s:a:0", "title=English stereo",
            "-metadata:s:a:1", "language=fra", "-metadata:s:a:1", "title=French stereo",
            "-metadata:s:s:0", "language=eng", "-metadata:s:s:1", "language=fra",
            str(mkv),
        )

    # Silent video (no audio stream at all) — exercises the "no audio track" UI state.
    silent = MEDIA / "clip-silent.mp4"
    if needs_build(silent, force):
        print(f"  building {silent.relative_to(ROOT)}")
        ffmpeg(
            "-f", "lavfi", "-i", video_src(6),
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-an", str(silent),
        )

    # Portrait 9:16 — aspect-ratio and letterboxing tests.
    portrait = MEDIA / "clip-portrait.mp4"
    if needs_build(portrait, force):
        print(f"  building {portrait.relative_to(ROOT)}")
        ffmpeg(
            "-f", "lavfi", "-i", video_src(6, size="240x426", rate=30),
            "-f", "lavfi", "-i", audio_src(6),
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest", str(portrait),
        )


def make_big(force: bool) -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)
    big = MEDIA / "clip-4k.mp4"
    if needs_build(big, force):
        print(f"  building {big.relative_to(ROOT)} (4K, may take a minute)")
        ffmpeg(
            "-f", "lavfi", "-i", video_src(5, size="3840x2160", rate=30),
            "-f", "lavfi", "-i", audio_src(5),
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest", str(big),
        )


# --------------------------------------------------------------------------- audio

# ffmpeg metadata keys (NOT the `-metadata` CLI flag spelling).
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


def make_audio(force: bool) -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)
    targets = [
        ("track.mp3", ["-c:a", "libmp3lame", "-b:a", "128k"]),
        ("track.flac", ["-c:a", "flac"]),
        ("track.ogg", ["-c:a", "libvorbis", "-q:a", "4"]),
        ("track.m4a", ["-c:a", "aac", "-b:a", "128k"]),
    ]
    for name, codec in targets:
        out = MEDIA / name
        if not needs_build(out, force):
            continue
        print(f"  building {out.relative_to(ROOT)}")
        meta: list[str] = []
        for key, value in TAGS:
            meta += ["-metadata", f"{key}={value}"]
        ffmpeg("-f", "lavfi", "-i", audio_src(5), *codec, *meta, str(out))


# --------------------------------------------------------------------------- subs / playlists

def write_srt(path: Path, text: str) -> None:
    path.write_text(
        "1\n00:00:00,500 --> 00:00:03,000\n" + text + "\n\n"
        "2\n00:00:04,000 --> 00:00:07,000\n" + text + " (second)\n",
        encoding="utf-8",
    )


def make_subs(force: bool) -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)
    for name, text in (("sub-en.srt", "English subtitle line"), ("sub-fr.srt", "Sous-titre francais")):
        path = MEDIA / name
        if needs_build(path, force):
            print(f"  building {path.relative_to(ROOT)}")
            write_srt(path, text)
    ass = MEDIA / "sub-styled.ass"
    if needs_build(ass, force):
        print(f"  building {ass.relative_to(ROOT)}")
        ass.write_text(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 240\n\n"
            "[V4+ Styles]\n"
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, "
            "Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, "
            "Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
            "Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,"
            "0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n"
            "[Events]\n"
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
            "Dialogue: 0,0:00:00.50,0:00:04.00,Default,,0,0,0,,Styled subtitle line\n",
            encoding="utf-8",
        )


def make_playlists(force: bool) -> None:
    MEDIA.mkdir(parents=True, exist_ok=True)
    m3u = MEDIA / "playlist.m3u"
    if needs_build(m3u, force):
        print(f"  building {m3u.relative_to(ROOT)}")
        m3u.write_text(
            "#EXTM3U\n"
            "#EXTINF:12,Fixture clip\n"
            "clip-h264-aac.mp4\n"
            "#EXTINF:5,Fixture song\n"
            "track.mp3\n",
            encoding="utf-8",
        )
    m3u8 = MEDIA / "playlist.m3u8"
    if needs_build(m3u8, force):
        print(f"  building {m3u8.relative_to(ROOT)}")
        m3u8.write_text("#EXTM3U\nclip-multitrack.mkv\ntrack.flac\n", encoding="utf-8")
    # A playlist pointing at a missing file: the loader must skip it, not fail.
    bad = MEDIA / "playlist-with-missing.m3u"
    if needs_build(bad, force):
        print(f"  building {bad.relative_to(ROOT)}")
        bad.write_text("#EXTM3U\ndoes-not-exist.mp4\nclip-silent.mp4\n", encoding="utf-8")


# --------------------------------------------------------------------------- library

def make_library(force: bool) -> None:
    """Nested tree mirroring a real library, for scan/grouping tests."""
    layout = {
        "music/Artist One/Album A/01 - First Track.mp3": "track.mp3",
        "music/Artist One/Album A/02 - Second Track.mp3": "track.mp3",
        "music/Artist One/Album B/01 - Other Track.flac": "track.flac",
        "music/Artist Two/Album C/01 - Song.ogg": "track.ogg",
        "videos/Films/Clip.mp4": "clip-h264-aac.mp4",
        "videos/Films/Multi.mkv": "clip-multitrack.mkv",
        "videos/Home/Portrait.mp4": "clip-portrait.mp4",
    }
    for rel, source in layout.items():
        dest = LIBRARY / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        if needs_build(dest, force):
            print(f"  building {dest.relative_to(ROOT)}")
            shutil.copyfile(MEDIA / source, dest)


def make_broken(force: bool) -> None:
    BROKEN.mkdir(parents=True, exist_ok=True)
    # Truncated container: has the ftyp header, then stops.
    truncated = BROKEN / "truncated.mp4"
    if needs_build(truncated, force):
        print(f"  building {truncated.relative_to(ROOT)}")
        data = (MEDIA / "clip-h264-aac.mp4").read_bytes()
        truncated.write_bytes(data[: len(data) // 20])
    # Not media at all.
    junk = BROKEN / "not-media.mp4"
    if needs_build(junk, force):
        print(f"  building {junk.relative_to(ROOT)}")
        junk.write_bytes(b"this is not a media file\n" * 100)
    empty = BROKEN / "empty.mkv"
    if needs_build(empty, force):
        print(f"  building {empty.relative_to(ROOT)}")
        empty.write_bytes(b"")


# --------------------------------------------------------------------------- main

GROUPS = {
    "video": make_video,
    "audio": make_audio,
    "subs": make_subs,
    "playlists": make_playlists,
    "library": make_library,
    "broken": make_broken,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--big", action="store_true", help="also generate the 4K clip (slow, ~40 MB)")
    parser.add_argument("--only", choices=[*GROUPS, "all"], default="all", help="generate a single group")
    parser.add_argument("--force", action="store_true", help="regenerate files that already exist")
    args = parser.parse_args()

    if shutil.which("ffmpeg") is None:
        print("make_fixtures: ffmpeg not found in PATH", file=sys.stderr)
        return 1

    print(f"fixtures -> {FIXTURES.relative_to(ROOT)}")
    groups = GROUPS if args.only == "all" else {args.only: GROUPS[args.only]}
    try:
        for name, fn in groups.items():
            print(f"[{name}]")
            fn(args.force)
            # The library tree copies media files, so it needs them to exist first.
            if name == "library" and not any(MEDIA.iterdir()):
                print("  warning: library built from an empty media dir", file=sys.stderr)
        if args.big:
            print("[big]")
            make_big(args.force)
    except RuntimeError as exc:
        print(f"make_fixtures: {exc}", file=sys.stderr)
        return 1

    total = sum(p.stat().st_size for p in FIXTURES.rglob("*") if p.is_file())
    count = sum(1 for p in FIXTURES.rglob("*") if p.is_file())
    print(f"\ndone: {count} files, {total / 1e6:.1f} MB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
