"""Add chapter titles to the real timer controls captured by verify_desktop_clicks."""
import json
from pathlib import Path
import subprocess
import tomllib


def render(source: Path, captions, output: Path):
    base = Path(__file__).resolve().parents[1]
    assets = base / "apps/presenter/assets"
    version = tomllib.loads((base / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    fonts = assets / "fonts"
    raw_time = subprocess.check_output(["ffprobe", "-v", "error", "-show_entries",
                                       "format=duration", "-of", "csv=p=0", source], text=True)
    seconds = float(raw_time.strip())
    if not 23 < seconds < 120 or len(captions) != 9:
        raise ValueError("Unexpected timer demonstration length or incomplete recording")
    (source.with_suffix(".json")).write_text(json.dumps(captions, ensure_ascii=False, indent=2))
    filters = [
        "[0:v]setpts=PTS-STARTPTS,scale=502:690:flags=lanczos,setsar=1,"
        "pad=1280:800:708:54:color=0x14131d,"
        "drawbox=x=706:y=52:w=506:h=694:c=0x555166:t=2,"
        "drawbox=x=74:y=706:w=540:h=3:c=0x37344d:t=fill,"
        "drawbox=x=74:y=188:w=49:h=3:c=0x9783ff:t=fill[card]",
        "[1:v]scale=50:50:flags=lanczos[logo]",
        "[card][logo]overlay=72:60:eof_action=repeat",
    ]

    def title(s, font, x, y, color, size, when=None):
        # textfile keeps punctuation and Cyrillic independent of filter syntax.
        p = source.parent / f"line-{len(filters)}.txt"
        p.write_text(s)
        args = (f"drawtext=fontfile='{fonts/font}':textfile='{p}':expansion=none:"
                f"fontsize={size}:fontcolor=0x{color}:x={x}:y={y}:line_spacing=15")
        if when is not None:
            args += f":enable='gte(t,{when[0]})*lt(t,{when[1]})'"
        filters.append(args)

    body = "Roboto-Regular.ttf"
    bold = "Roboto-Bold.ttf"
    title("Ekkya Studio", bold, 139, 73, "f1f0ff", 29)
    title(version, body, 332, 79, "aaa5c4", 21)
    title("ТАЙМЕРЫ   /   CTRL + SHIFT + C", bold, 74, 656, "8e8aa9", 18)
    for i, (start, (name, description, section)) in enumerate(captions):
        end = captions[i+1][0] if i+1 < len(captions) else seconds + 1
        when = start, end
        title(f"{i+1:02}   /   {len(captions):02}       {section.upper()}", bold, 74, 233, "b6a4ff", 21, when)
        title(name, bold, 72, 296, "f3f3fa", 49, when)
        title(description, body, 74, 392, "c4c0d7", 29, when)
        length = round(540 * (i + 1) / len(captions))
        filters.append(f"drawbox=x=74:y=706:w={length}:h=3:c=0x9783ff:t=fill:enable='gte(t,{start})*lt(t,{end})'")
    graph = ";".join(filters[:3]) + "," + ",".join(filters[3:]) + ",format=yuv420p[out]"
    subprocess.run(["ffmpeg", "-y", "-nostats", "-loglevel", "error", "-i", source,
                    "-i", assets / "app-icon.png", "-filter_complex", graph, "-map", "[out]",
                    "-an", "-c:v", "libx264", "-crf", "15", "-threads", "3",
                    "-preset", "medium", "-map_metadata", "-1", "-movflags", "+faststart",
                    output], check=True)

