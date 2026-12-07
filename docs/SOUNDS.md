# Sounds

Office Poke ships **no audio files**. Every sound is synthesised at play
time with the Web Audio API in [`src/sounds.js`](../src/sounds.js), from
oscillators (sine and triangle waves with pitch and volume envelopes) and, for
the knock, a short burst of generated noise. The sounds are therefore original
works of this project, covered by its MIT licence, with no third-party assets
and no licensing to track. They add no download size.

| Name | What it is |
|---|---|
| Tone | One 740 Hz sine beep (the original Attention sound) |
| Two tones | 660 Hz then 880 Hz (the original Come here sound) |
| Soft chime | A bell-like chord at 880 Hz with soft upper partials and a long fade |
| Ping | A short bright 1760 Hz ping |
| Boop | A quick downward 620 → 300 Hz boop |
| Doorbell | "Ding-dong": E5 then C5 on a triangle wave |
| Knock-knock | Two pairs of knocks: a low thump plus low-passed noise |

Users choose one sound for Attention and one for Come here, plus a volume, in
**Settings → General**. Sound is off by default. The ▶ button previews a
sound even while sound is off.

To add a sound: add a function to `SYNTH` and a label to `SOUNDS` in
`src/sounds.js`, and the name to `SOUND_NAMES` in `src-tauri/src/settings.rs`.
If you ever add a recorded sample instead, use only CC0 or public-domain
audio, keep it under about 20 KB, and record its source and licence here.
