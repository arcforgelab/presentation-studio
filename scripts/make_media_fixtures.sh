#!/usr/bin/env bash
# Generate new, non-personal benchmarks without modifying any existing files.
set -euo pipefail
dest=${1:?Provide a new directory}
mkdir -- "$dest"
if ffmpeg -loglevel error -f lavfi -i color=size=128x128 -vframes 1 -c:v h264_nvenc -f null - >/dev/null 2>&1; then
    codec=(-c:v h264_nvenc -preset p4)
    rate=(-rc cbr)
else
    codec=(-c:v libx264 -preset veryfast)
    rate=(-x264-params nal-hrd=cbr -minrate 64M)
fi
ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=size=3840x2160:rate=60 \
    -f lavfi -i sine=frequency=630:sample_rate=48000 -t 10 -map 0:v -map 1:a "${codec[@]}" \
    -pix_fmt yuv420p "${rate[@]}" -b:v 64M -maxrate 64M -bufsize 128M -g 60 -bf 2 \
    -c:a aac -b:a 160k -movflags +faststart "$dest/short-uhd.mp4"
ffmpeg -hide_banner -loglevel error -stream_loop 17 -i "$dest/short-uhd.mp4" -t 180 -map 0 -c copy -movflags +faststart "$dest/long-uhd.mp4"
ffmpeg -hide_banner -loglevel error -i "$dest/short-uhd.mp4" -vf scale=1920:1080 "${codec[@]}" -b:v 14M -g 60 -bf 2 -c:a copy -movflags +faststart "$dest/short-hd.mp4"
ffmpeg -hide_banner -loglevel error -i "$dest/short-uhd.mp4" -r 30 "${codec[@]}" -b:v 38M -g 30 -bf 2 -c:a copy -movflags +faststart "$dest/short-uhd30.mp4"
# Optional 12-minute ZIP64 and streaming fixture. Repeat only the video
# track so AAC padding cannot move video timestamps at the loop boundaries.
if [[ "${2:-}" == "--huge" ]]; then
    ffmpeg -loglevel error -i "$dest/short-uhd.mp4" -map 0:v -c copy "$dest/short-uhd-video.mp4"
    ffmpeg -loglevel error -stream_loop 71 -i "$dest/short-uhd-video.mp4" \
        -f lavfi -i sine=frequency=630:sample_rate=48000 -t 720 -map 0:v -map 1:a \
        -c:v copy -c:a aac -b:a 160k -movflags +faststart "$dest/huge-uhd.mp4"
fi
for path in "$dest"/*.mp4; do
    ffprobe -hide_banner -loglevel error -select_streams v:0 -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration,size,bit_rate -of json "$path" > "$path.json"
done
