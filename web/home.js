"use strict";
// The home page of termamp.com: the videos, the globe with its six stations, the themes and
// the downloads. The page reads fine without it. The globe is the app's own drawing
// (crates/ui/src/globe/), in JavaScript.

const root = document.documentElement;
const $ = (selector) => document.querySelector(selector);
const $$ = (selector) => [...document.querySelectorAll(selector)];
const still = matchMedia("(prefers-reduced-motion: reduce)");

// The videos: they play while they're on the screen, each with a Pause button. Someone who
// asked their system for less motion starts them with it.
for (const video of $$("video")) {
  let paused = still.matches;
  const button = document.createElement("button");
  button.className = "pause";
  const show = () => (button.textContent = paused ? "Play the video" : "Pause the video");
  const seen = new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting && !paused) video.play().catch(() => {});
    else video.pause();
  }, { threshold: 0.2 });
  button.addEventListener("click", () => {
    paused = !paused;
    if (paused) video.pause();
    else video.play().catch(() => {});
    show();
  });
  video.controls = false;
  video.parentElement.append(button);
  show();
  seen.observe(video);
}

// The globe.

/** Its width and height, in blocks. */
const SIZE = 100;
const RADIUS = SIZE / 2;
/** A turn to a station takes this long, in milliseconds. */
const TURN = 1200;
/** Where the day meets the night, a pattern of blocks instead of a hard line. */
const DITHER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/** The world's land, white on black, a pixel a degree: crates/ui/assets/land.pbm, smaller. */
const LAND = "data:image/png;base64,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";

const pen = $("#globe").getContext("2d");
const radians = (degrees) => (degrees * Math.PI) / 180;
const degrees = (angle) => (angle * 180) / Math.PI;
/** An angle from -180 to 180. */
const around = (angle) => ((((angle + 180) % 360) + 360) % 360) - 180;

const stations = $$(".listen button").map((button) => {
  const [latitude, longitude] = button.dataset.at.split(",").map(Number);
  return { button, latitude, longitude, name: button.querySelector(".name").textContent, place: button.querySelector(".place") };
});
for (const station of stations) station.town = station.place.textContent;

let land = null;
let shown = stations[0];
let turn = { from: shown, to: shown, since: -TURN };

/** A colour of the theme's, from the stylesheet, as red, green and blue. */
function colour(name) {
  const hex = getComputedStyle(root).getPropertyValue(`--${name}`).trim();
  return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
}
const mix = (a, b, t) => a.map((from, i) => from + (b[i] - from) * t);

/** Where the sun is overhead now. */
function sun() {
  const days = (Date.now() / 1000 - 946728000) / 86400; // since 2000-01-01 12:00 UTC
  const anomaly = radians(357.528 + 0.9856003 * days);
  const ecliptic = radians(280.46 + 0.9856474 * days + 1.915 * Math.sin(anomaly) + 0.02 * Math.sin(2 * anomaly));
  const tilt = radians(23.439);
  const ascension = degrees(Math.atan2(Math.cos(tilt) * Math.sin(ecliptic), Math.cos(ecliptic)));
  return {
    longitude: around(ascension - 280.46061837 - 360.98564736629 * days),
    latitude: degrees(Math.asin(Math.sin(tilt) * Math.sin(ecliptic))),
  };
}

/** Where the globe faces at `now`: on its way, the short way round. */
function facing(now) {
  const done = Math.min((now - turn.since) / TURN, 1);
  const eased = done * done * (3 - 2 * done);
  return {
    longitude: around(turn.from.longitude + around(turn.to.longitude - turn.from.longitude) * eased),
    latitude: turn.from.latitude + (turn.to.latitude - turn.from.latitude) * eased,
  };
}

/** The block a place is on, or nothing when it's on the far side. */
function block(place, view) {
  const [latitude, middle, east] = [place.latitude, view.latitude, place.longitude - view.longitude].map(radians);
  if (Math.sin(middle) * Math.sin(latitude) + Math.cos(middle) * Math.cos(latitude) * Math.cos(east) < 0) return null;
  const x = Math.cos(latitude) * Math.sin(east);
  const y = Math.cos(middle) * Math.sin(latitude) - Math.sin(middle) * Math.cos(latitude) * Math.cos(east);
  return [Math.floor(RADIUS + x * RADIUS), Math.floor(RADIUS - y * RADIUS)];
}

function paint() {
  if (!land) return;
  const now = performance.now();
  const view = facing(now);
  const [viewSin, viewCos] = [Math.sin(radians(view.latitude)), Math.cos(radians(view.latitude))];
  const overhead = sun();
  const [sunSin, sunCos] = [Math.sin(radians(overhead.latitude)), Math.cos(radians(overhead.latitude))];
  const [page, sea, ground, rim, spot, dot] = ["page", "selection", "land", "line", "spot", "text"].map(colour);
  const [nightSea, nightGround] = [mix(page, sea, 0.35), mix(page, ground, 0.35)];
  const picture = pen.createImageData(SIZE, SIZE);
  const put = (column, row, [red, green, blue]) => picture.data.set([red, green, blue, 255], (row * SIZE + column) * 4);

  for (let row = 0; row < SIZE; row++) {
    for (let column = 0; column < SIZE; column++) {
      const [x, y] = [(column + 0.5 - RADIUS) / RADIUS, (RADIUS - row - 0.5) / RADIUS];
      const out = Math.hypot(x, y);
      if (out > 1) continue;
      if (out > 1 - 1 / RADIUS) {
        put(column, row, rim);
        continue;
      }
      const z = Math.sqrt(1 - out * out);
      const latitude = Math.asin(y * viewCos + z * viewSin);
      const longitude = view.longitude + degrees(Math.atan2(x, z * viewCos - y * viewSin));
      const light = Math.sin(latitude) * sunSin + Math.cos(latitude) * sunCos * Math.cos(radians(longitude - overhead.longitude));
      const day = light > ((DITHER[row % 4][column % 4] + 0.5) / 16 - 0.5) * 0.15;
      const at = Math.floor(90 - degrees(latitude)) * 360 + Math.floor(around(longitude) + 180);
      if (land[at]) put(column, row, day ? ground : nightGround);
      else put(column, row, day ? sea : nightSea);
    }
  }

  // The six stations: a dot each, with a dark edge, and the one it turns to bigger.
  const mark = (station, size, paint) => {
    const at = block(station, view);
    if (!at) return;
    for (let down = -size - 1; down <= size + 1; down++) {
      for (let across = -size - 1; across <= size + 1; across++) {
        const [column, row, away] = [at[0] + across, at[1] + down, Math.hypot(across, down)];
        if (away > size + 1 || Math.min(column, row) < 0 || Math.max(column, row) >= SIZE) continue;
        put(column, row, away <= size ? paint : page);
      }
    }
  };
  for (const station of stations) if (station !== shown) mark(station, 1, dot);
  mark(shown, 3, spot);

  pen.putImageData(picture, 0, 0);
  if (now - turn.since < TURN) requestAnimationFrame(paint);
}

/** The place's name and its time, under the globe. */
function caption() {
  $("#place").textContent = shown.town;
  $("#time").textContent = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", timeZone: shown.button.dataset.zone }).format();
}

/** Turns the globe to a station. */
function face(station) {
  if (station === shown) return;
  const now = performance.now();
  turn = { from: facing(now), to: station, since: still.matches ? now - TURN : now };
  shown = station;
  caption();
  requestAnimationFrame(paint);
}

// The stations: one plays at a time. Pointing at one turns the globe to it.
const audio = new Audio();
let playing = null;

/** What a station's row says instead of its town, or its town again. */
const say = (station, text) => (station.place.textContent = text || station.town);
const note = (text) => ($(".note").textContent = text);

function stop() {
  if (!playing) return;
  playing.button.setAttribute("aria-pressed", "false");
  say(playing);
  playing = null;
  audio.removeAttribute("src"); // live radio: stop the download too
  audio.load();
  note("");
}

function play(station) {
  stop();
  playing = station;
  station.button.setAttribute("aria-pressed", "true");
  say(station, "connecting…");
  audio.src = station.button.dataset.stream;
  audio.play().catch(() => {}); // problems arrive as the "error" event
}

audio.addEventListener("playing", () => playing && (say(playing, "playing"), note(`${playing.name} is playing. Press it again to stop.`)));
audio.addEventListener("waiting", () => playing && say(playing, "buffering…"));
audio.addEventListener("error", () => {
  if (!playing) return; // stopped on purpose
  const { name } = playing;
  stop();
  note(`${name} isn't playing right now. Try another one.`);
});

for (const station of stations) {
  const { button } = station;
  button.setAttribute("aria-pressed", "false");
  button.addEventListener("click", () => {
    face(station);
    if (station === playing) stop();
    else play(station);
  });
  button.addEventListener("pointerenter", (event) => event.pointerType === "mouse" && face(station));
  button.addEventListener("focus", () => face(station));
}
$(".listen ul").addEventListener("pointerleave", () => playing && face(playing));

const world = new Image();
world.addEventListener("load", () => {
  const canvas = Object.assign(document.createElement("canvas"), { width: world.width, height: world.height });
  const map = canvas.getContext("2d");
  map.drawImage(world, 0, 0);
  land = map.getImageData(0, 0, world.width, world.height).data.filter((_, i) => i % 4 === 0);
  paint();
});
world.src = LAND;
$("#listen").hidden = false;
caption();
// The time, and the night moving on.
setInterval(() => (caption(), paint()), 10_000);

// The themes: a button wears its own; pressing it, the page does, with the picture under it.
const choices = $$(".choose button");
$(".choose").hidden = false;

function wear(choice) {
  for (const button of choices) button.setAttribute("aria-pressed", String(button === choice));
  root.dataset.theme = choice.dataset.theme;
  $('meta[name="theme-color"]').content = getComputedStyle(root).getPropertyValue("--page").trim();
  $("#worn").src = `media/theme-${choice.dataset.theme}.webp`;
  $("#worn").alt = `termamp's player, playlist and globe in the theme ${choice.textContent}`;
  paint();
}
for (const choice of choices) choice.addEventListener("click", () => wear(choice));
document.addEventListener("keydown", (event) => {
  if (event.key !== "t" || event.metaKey || event.ctrlKey || event.altKey || event.repeat) return;
  const worn = choices.findIndex((choice) => choice.getAttribute("aria-pressed") === "true");
  wear(choices[(worn + 1) % choices.length]);
});
// The other pictures, ready before they're needed.
new IntersectionObserver(([entry], observer) => {
  if (!entry.isIntersecting) return;
  observer.disconnect();
  for (const { dataset } of choices) new Image().src = `media/theme-${dataset.theme}.webp`;
}, { rootMargin: "50%" }).observe($(".choose"));

// The downloads and the commands: the visitor's own system first. The page has the Mac first.
// A phone can't run termamp: the stations here.
const agent = navigator.userAgent;
if (/iPhone|iPad|Android/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1)) {
  $(".get").prepend(Object.assign(document.createElement("a"), { href: "#listen", textContent: "Try a station here" }));
} else {
  const system = /Windows/.test(agent) ? "windows" : /Linux|X11/.test(agent) ? "linux" : "mac";
  for (const list of $$(".get, .ways, .commands")) {
    list.prepend(...list.querySelectorAll(`:scope > [data-system="${system}"]`));
  }
}

// Both systems stop an app without a paid certificate, once: say so when it matters.
const firstOpen = {
  mac: "It's downloading. The first time you open it, macOS stops it. ",
  windows: "It's downloading. Windows may stop it the first time. ",
};
for (const link of $$(".get a[data-system]")) {
  const text = firstOpen[link.dataset.system];
  if (!text) continue;
  link.addEventListener("click", () => {
    const how = Object.assign(document.createElement("a"), { href: "#download", textContent: "Here's how to open it" });
    $(".after").replaceChildren(text, how, ".");
  });
}

// The commands for a terminal: a button that copies each, and says so to screen readers too.
const copied = Object.assign(document.createElement("p"), { className: "unseen" });
copied.setAttribute("role", "status");
$(".commands").after(copied);
for (const code of $$(".commands code")) {
  const button = Object.assign(document.createElement("button"), { textContent: "Copy" });
  button.setAttribute("aria-label", `Copy ${code.textContent}`);
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = copied.textContent = "Copied";
      setTimeout(() => {
        button.textContent = "Copy";
        copied.textContent = "";
      }, 1500);
    } catch {
      getSelection().selectAllChildren(code); // the browser won't: it's ready for Cmd or Ctrl + C
    }
  });
  code.after(button);
}
