// Poke sounds, synthesised with the Web Audio API.
//
// There are no audio files: every sound below is generated from oscillators
// and noise in this file, so it is covered by the project's MIT licence and
// adds no download size. See docs/SOUNDS.md.

const SOUNDS = {
  tone: "Tone",
  two_tone: "Two tones",
  soft_chime: "Soft chime",
  ping: "Ping",
  boop: "Boop",
  doorbell: "Doorbell",
  knock: "Knock-knock",
};

let audioCtx = null;

// Envelope: silence -> peak in `attack` s -> silence after `decay` s.
function env(ctx, gain, t, peak, attack, decay) {
  gain.gain.setValueAtTime(0.0001, t);
  gain.gain.exponentialRampToValueAtTime(peak, t + attack);
  gain.gain.exponentialRampToValueAtTime(0.0001, t + attack + decay);
}

function osc(ctx, out, { type = "sine", freq, t, peak = 0.3, attack = 0.01, decay = 0.25, to = null }) {
  const o = ctx.createOscillator();
  const g = ctx.createGain();
  o.type = type;
  o.frequency.setValueAtTime(freq, t);
  if (to) o.frequency.exponentialRampToValueAtTime(to, t + attack + decay);
  env(ctx, g, t, peak, attack, decay);
  o.connect(g).connect(out);
  o.start(t);
  o.stop(t + attack + decay + 0.05);
}

function knockAt(ctx, out, t) {
  // A knuckle on wood: a short low thump plus a burst of filtered noise.
  osc(ctx, out, { freq: 170, to: 90, t, peak: 0.5, attack: 0.003, decay: 0.09 });
  const len = Math.floor(ctx.sampleRate * 0.05);
  const buf = ctx.createBuffer(1, len, ctx.sampleRate);
  const data = buf.getChannelData(0);
  for (let i = 0; i < len; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / len);
  const src = ctx.createBufferSource();
  src.buffer = buf;
  const lp = ctx.createBiquadFilter();
  lp.type = "lowpass";
  lp.frequency.value = 900;
  const g = ctx.createGain();
  g.gain.value = 0.6;
  src.connect(lp).connect(g).connect(out);
  src.start(t);
}

const SYNTH = {
  tone: (ctx, out, t) => osc(ctx, out, { freq: 740, t, peak: 0.3, attack: 0.02, decay: 0.25 }),
  two_tone: (ctx, out, t) => {
    osc(ctx, out, { freq: 660, t, peak: 0.3, attack: 0.02, decay: 0.25 });
    osc(ctx, out, { freq: 880, t: t + 0.16, peak: 0.3, attack: 0.02, decay: 0.25 });
  },
  soft_chime: (ctx, out, t) => {
    // A bell-like chord: fundamental plus soft upper partials, long decay.
    osc(ctx, out, { freq: 880, t, peak: 0.22, attack: 0.01, decay: 1.2 });
    osc(ctx, out, { freq: 1320, t, peak: 0.08, attack: 0.01, decay: 0.9 });
    osc(ctx, out, { freq: 2200, t, peak: 0.03, attack: 0.01, decay: 0.5 });
  },
  ping: (ctx, out, t) => {
    osc(ctx, out, { freq: 1760, t, peak: 0.25, attack: 0.004, decay: 0.45 });
    osc(ctx, out, { freq: 2640, t, peak: 0.06, attack: 0.004, decay: 0.25 });
  },
  boop: (ctx, out, t) => osc(ctx, out, { freq: 620, to: 300, t, peak: 0.35, attack: 0.01, decay: 0.16 }),
  doorbell: (ctx, out, t) => {
    // Ding-dong: E5 then C5 on a triangle wave.
    osc(ctx, out, { type: "triangle", freq: 659.25, t, peak: 0.35, attack: 0.01, decay: 0.9 });
    osc(ctx, out, { type: "triangle", freq: 523.25, t: t + 0.45, peak: 0.35, attack: 0.01, decay: 1.1 });
  },
  knock: (ctx, out, t) => {
    for (const dt of [0, 0.14, 0.5, 0.64]) knockAt(ctx, out, t + dt);
  },
};

// Play `name` at `volume` (0..1). Unknown names fall back to "tone".
function playSound(name, volume = 0.6) {
  try {
    audioCtx = audioCtx || new AudioContext();
    if (audioCtx.state === "suspended") audioCtx.resume();
    const master = audioCtx.createGain();
    master.gain.value = Math.max(0, Math.min(1, volume));
    master.connect(audioCtx.destination);
    (SYNTH[name] || SYNTH.tone)(audioCtx, master, audioCtx.currentTime + 0.02);
  } catch (_) {
    /* sound is optional */
  }
}
