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

# video NAME [SECONDS]: the take as a video (MP4), and a picture of it (WebP) to show before
# it plays, for the site: its first, or the one after so many seconds.
video() {
    $ffmpeg -i $work/$1.mkv -an -vf "format=yuv420p" -c:v libx264 -preset slow -crf 21 \
        -tune animation -movflags +faststart $media/$1.mp4
    $ffmpeg -ss ${2:-0} -i $work/$1.mkv -frames:v 1 -c:v libwebp -lossless 1 $media/$1.webp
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

# "How to use termamp" (web/how-to/), a video for each step but the first: what someone new
# is asked; the player; the playlist and the globe; a search; the code for a phone.
howto() {
    rm -rf $work/fresh && mkdir $work/fresh && cp $work/home/stations.json $work/home/home.json $work/fresh/
    record $work/fresh text:42 size:2700x1950 crop:462,494,1774,998 see:ffmpeg wait:1 rec:$work/how-pick.mkv wait:0.5 \
        to:Rock click wait:0.3 to:Alternative click wait:0.3 to:Jazz click wait:0.8 key:enter wait:1.3 key:esc wait:1.2 \
        key:down wait:0.2 key:down wait:0.5 key:s wait:0.9 key:s wait:1.2 cut
    take how-listen text:42 size:3240x3240 crop:60,250,1550,984 $ready key:2 song key:1 song wait:3 \
        rec:$work/how-listen.mkv wait:1.2 to:›› click wait:3.2 to:Pause click wait:1.2 click wait:2
    take how-keep text:42 size:3240x3240 crop:1640,225,1540,1000 $ready key:5 song key:1 song wait:3 \
        rec:$work/how-keep.mkv wait:0.6 to:★#3 click wait:1.4 key:u wait:1.2 off key:5 wait:3.4
    take how-find text:42 size:1680x2100 crop:0,856,1680,740 see:ffmpeg wait:1 key:esc key:1 song wait:2 \
        rec:$work/how-find.mkv wait:0.4 to:search_stations click off wait:0.2 type:radio_paradse wait:2 \
        key:esc key:esc wait:0.4 key:/ type:#jazz wait:2
    take how-phone text:28 size:1800x1300 crop:76,56,1664,1176 $ready key:1 song wait:2 key:c wait:0.8 \
        rec:$work/how-phone.mkv wait:1.2 to:ESKA_ROCK click wait:1.2 to:KINK click wait:1.6 off wait:0.6
    video how-pick 3
    video how-listen
    video how-keep
    video how-find 3.5
    video how-phone
}

for name in "${@:-all}"; do
    case $name in
    all) tour && globe && browse && themes && howto ;;
    tour | globe | browse | themes | howto) $name ;;
    *) echo "No such video: $name" >&2 && exit 1 ;;
    esac
done
