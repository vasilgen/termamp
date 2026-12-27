#!/bin/sh
# Records the videos of the website and the README, in web/media/:
#
#     scripts/videos.sh                 all of them (about 5 minutes)
#     scripts/videos.sh tour globe      only these: tour, globe, browse, themes, howto
#
# The app plays real stations while it records, aloud: mute the computer. It needs ffmpeg.
# What it does is in the steps below; what each step means is in
# crates/desktop/examples/record/main.rs. The lists of stations change from day to day: if a
# step's text "isn't on the screen", choose another station. Look at the videos before you
# use them: what's on the radio is up to the stations.
set -eu
cd "$(dirname "$0")/.."

ffmpeg="ffmpeg -y -loglevel error"
media=web/media
work=target/videos
start=crates/desktop/examples/record
mkdir -p "$media" "$work"
cargo build --release -p termamp-desktop --example record

# The stations are there. After a new build the app shows its keys: close that.
ready="see:stations_·_ffmpeg wait:1 key:esc"

# record HOME steps...: the app with its files in HOME, for someone in New York.
record() {
    home=$1
    shift
    TERMAMP_HOME=$home TZ=America/New_York target/release/examples/record "$@"
}

# The app as someone has it who has used it for a while: a playlist, and a few stations
# and songs played. Made once; delete target/videos to start again.
if [ ! -d $work/home ]; then
    rm -rf $work/new && mkdir $work/new
    cp $start/playlist.json $work/new/favorites.json
    echo '{"theme": "Classic", "volume": 0.7, "units": "celsius", "intro": "1"}' >$work/new/settings.json
    record $work/new size:2560x1680 $ready \
        key:9 song key:8 song key:7 song key:4 song key:3 song wait:2
    mv $work/new $work/home
fi

# take NAME steps...: records NAME.mkv, with nothing lost.
take() {
    name=$1
    shift
    echo "$name"
    rm -rf $work/$name && cp -R $work/home $work/$name
    record $work/$name "$@" cut
}

# video NAME: the take as a video (MP4), and its first picture (WebP), for the site.
video() {
    $ffmpeg -i $work/$1.mkv -an -vf "format=yuv420p" -c:v libx264 -preset slow -crf 21 \
        -tune animation -movflags +faststart $media/$1.mp4
    $ffmpeg -i $work/$1.mkv -frames:v 1 -c:v libwebp -lossless 1 $media/$1.webp
}

# gif NAME CROP WIDTH FRAMES: the take as a GIF, for the README.
gif() {
    $ffmpeg -i $work/$1.mkv -vf "$2fps=$4,scale=$3:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" $media/$1.gif
}

# Playing a station, liking a song, searching, and the themes.
tour() {
    take tour text:28 size:2560x1680 $ready \
        key:6 song wait:3 key:5 song wait:3 key:1 song wait:1.5 rec:$work/tour.mkv wait:1.2 \
        to:Radio_Robotic click click wait:3.4 to:♡#1 click wait:0.8 \
        to:search_stations click wait:0.2 type:#grunge wait:0.7 to:Rock_Antenne_-_Grunge click click wait:3.4 off \
        key:t wait:0.5 key:t wait:0.5 key:t wait:0.5 key:t wait:0.5 key:t wait:0.5 key:t wait:1
    video tour
    gif tour "" 1000 12
}

# The globe turning, close by.
globe() {
    take globe text:60 size:4960x3120 crop:4124,150,712,1020 $ready \
        key:3 song wait:1 key:5 song wait:1 key:9 song wait:1 key:1 song wait:3 rec:$work/globe.mkv wait:1.3 \
        key:3 wait:2.6 key:5 wait:2.8 key:9 wait:2.6 key:1 wait:2.4
    gif globe "crop=712:1012:0:8,pad=712:1060:0:48:0x0e0e16," 356 15
}

# A genre, a country and a city.
browse() {
    take browse text:28 size:2000x2600 crop:0,2060,2000,540 $ready \
        key:3 song wait:1 rec:$work/browse.mkv wait:0.8 \
        to:Alternative_\&_Indie click wait:0.9 to:Australia click wait:0.9 to:PBS_106.7FM click click wait:2.4 \
        to:‹_Genres+0 click wait:0.8 off wait:0.5
    video browse
    gif browse "" 1000 12
}

# A picture with all six themes for the README, and the top of the app in each for the site.
themes() {
    take themes text:28 size:2560x1680 $ready key:6 song wait:3 \
        key:t key:t key:t key:t key:t key:t wait:0.3 rec:$work/themes.mkv wait:1.6 \
        key:t wait:1.6 key:t wait:1.6 key:t wait:1.6 key:t wait:1.6 key:t wait:1.6
    $ffmpeg -i $work/themes.mkv -vf "fps=0.62,scale=800:-2:flags=lanczos,tile=3x2" -frames:v 1 \
        -c:v libwebp -quality 90 $media/themes-all.webp
    $ffmpeg -i $work/themes.mkv -vf "fps=0.62,crop=2560:690:0:0" -frames:v 6 $work/theme-%d.png
    i=0
    for theme in classic amber phosphor catppuccin gruvbox paper; do
        i=$((i + 1))
        $ffmpeg -i $work/theme-$i.png -c:v libwebp -lossless 1 $media/theme-$theme.webp
    done
}

# The pictures of "How to use termamp" (web/how-to/).
howto() {
    # The first question, as someone new sees it.
    rm -rf $work/fresh && mkdir $work/fresh && cp $work/home/stations.json $work/home/home.json $work/fresh/
    record $work/fresh text:28 size:1800x1300 see:ffmpeg wait:1 to:Rock click to:Alternative click to:Jazz click \
        off wait:0.3 rec:$work/how-pick.mkv wait:0.2 cut
    take how-listen text:28 size:2160x2160 $ready key:1 song wait:3 rec:$work/how-listen.mkv wait:0.2
    take how-find text:28 size:1120x1400 see:ffmpeg wait:1 key:esc key:1 song wait:2 to:search_stations click \
        wait:0.2 type:radio_paradse wait:1 off rec:$work/how-find.mkv wait:0.2
    take how-phone text:28 size:1800x1300 $ready key:1 song wait:2 key:c wait:0.6 rec:$work/how-phone.mkv wait:0.2
    picture pick pick 1190:644:312:322
    picture listen listen 1054:700:36:135
    picture keep listen 1054:700:1086:125
    picture find find 1120:640:0:556
    picture phone phone 1664:1176:76:56
}

# picture NAME TAKE CROP: a part of a take's first picture, for "How to use termamp".
picture() {
    $ffmpeg -i $work/how-$2.mkv -frames:v 1 -vf "crop=$3" -c:v libwebp -lossless 1 $media/how-$1.webp
}

for name in "${@:-all}"; do
    case $name in
    all) tour && globe && browse && themes && howto ;;
    tour | globe | browse | themes | howto) $name ;;
    *) echo "No such video: $name" >&2 && exit 1 ;;
    esac
done
