"use strict";
// The home page of termamp.com and "How to use termamp" (how-to/): the sections, the headings
// and the videos. Then, in home(), what only the home page has: the globe with its six
// stations, the themes and the downloads. The pages read fine without it. The globe is the
// app's own drawing (crates/ui/src/globe/), in JavaScript.

const root = document.documentElement;
const $ = (selector) => document.querySelector(selector);
const $$ = (selector) => [...document.querySelectorAll(selector)];
const still = matchMedia("(prefers-reduced-motion: reduce)");

/** Calls `then` once, when `element` comes on the screen. */
function whenSeen(element, then, options) {
  new IntersectionObserver((entries, observer) => {
    if (!entries.some((entry) => entry.isIntersecting)) return;
    observer.disconnect();
    then();
  }, options).observe(element);
}

// The sections: the one in the middle of the screen is marked in the top line.
const sections = $(".sections");
for (const link of $$(".sections [hidden]")) link.hidden = false; // its section needs this script
const middle = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) {
    const link = sections.querySelector(`[href="#${target.id}"]`);
    if (isIntersecting) {
      link.setAttribute("aria-current", "true");
      sections.style.setProperty("--at", `${link.offsetLeft}px`);
      sections.style.setProperty("--wide", link.offsetWidth);
    } else link.removeAttribute("aria-current");
  }
}, { rootMargin: "-50% 0px" });
for (const section of $$("main > [id]")) middle.observe(section);
// Scrolling settles on a section (style.css). Not with a mouse's wheel, which turns in
// notches (120 each to a browser): one is too short, and the page would go back every time.
addEventListener("wheel", ({ wheelDeltaY }) => {
  if (wheelDeltaY && wheelDeltaY % 120 === 0 && !/Mac/.test(navigator.userAgent)) root.classList.add("notches");
}, { passive: true });

/** How long the static on a heading lasts, in milliseconds, and in how many steps it clears. */
const STATIC = 400;
const STEPS = 8;

/** A heading comes in through static, as a station's name does in the app: at first some of
    its letters' blocks are out and some are dim, then fewer at each step. */
function tune(heading) {
  if (still.matches) return;
  const size = parseFloat(getComputedStyle(heading).fontSize) / 27; // a pixel of its letters
  const [width, height] = [Math.ceil(heading.offsetWidth / size), Math.ceil(heading.offsetHeight / size)];
  const canvas = Object.assign(document.createElement("canvas"), { className: "static", width, height });
  canvas.style.width = `${width * size}px`;
  const over = canvas.getContext("2d");
  over.fillStyle = getComputedStyle(document.body).backgroundColor;
  // The step at which each block clears. Those with a half left over are dim until then.
  const clears = Array.from({ length: width * height }, () => Math.random() * STEPS);
  const since = performance.now();
  const draw = () => {
    const step = Math.floor(((performance.now() - since) / STATIC) * STEPS);
    if (step >= STEPS) return canvas.remove();
    over.clearRect(0, 0, width, height);
    clears.forEach((at, i) => {
      if (at < step) return;
      over.globalAlpha = at % 1 < 0.5 ? 1 : 0.6;
      over.fillRect(i % width, Math.floor(i / width), 1, 1);
    });
    requestAnimationFrame(draw);
  };
  heading.append(canvas);
  draw();
}
for (const heading of $$("h1, h2")) whenSeen(heading, () => tune(heading), { threshold: 0.5 });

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

if ($("#globe")) home();

/** The rest is only the home page's (not indented, as it's the rest of the file). */
function home() {
// The globe.

/** Its width and height, in blocks. */
const SIZE = 100;
const RADIUS = SIZE / 2;
/** A turn to a station takes this long, in milliseconds. */
const TURN = 1200;
/** Where the day meets the night, a pattern of blocks instead of a hard line. */
const DITHER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/** The world's land, a bit a degree: crates/ui/assets/land.pbm, smaller, and compressed. */
const LAND = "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";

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
/** Where the globe faces until it's on the screen: then it turns to the first station. */
const AWAY = { latitude: -20, longitude: 110 };
let turn = { from: AWAY, to: AWAY, since: -TURN };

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
      if (land[at >> 3] & (128 >> (at & 7))) put(column, row, day ? ground : nightGround);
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
  if (station === turn.to) return;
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

// The land, unpacked. Not a picture read back from a canvas: Safari changes those pixels a
// little, against tracking, and the seas fill with specks.
const packed = Uint8Array.from(atob(LAND), (letter) => letter.charCodeAt(0));
new Response(new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate"))).arrayBuffer().then((bits) => {
  land = new Uint8Array(bits);
  paint();
});
$("#listen").hidden = false;
whenSeen($("#globe"), () => turn.to === AWAY && face(shown), { threshold: 0.6 });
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
// Pressed, the new colours fade in. With the key they're there at once.
for (const choice of choices) {
  choice.addEventListener("click", () => {
    if (still.matches || !document.startViewTransition) wear(choice);
    else document.startViewTransition(() => wear(choice));
  });
}
document.addEventListener("keydown", (event) => {
  if (event.key !== "t" || event.metaKey || event.ctrlKey || event.altKey || event.repeat) return;
  const worn = choices.findIndex((choice) => choice.getAttribute("aria-pressed") === "true");
  wear(choices[(worn + 1) % choices.length]);
});
// The other pictures, ready before they're needed.
whenSeen($(".choose"), () => {
  for (const { dataset } of choices) new Image().src = `media/theme-${dataset.theme}.webp`;
}, { rootMargin: "50%" });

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
} // home
