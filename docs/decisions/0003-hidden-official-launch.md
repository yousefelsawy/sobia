# ADR 0003: Launch through LMB's hidden official `--play` path

- Status: accepted
- Date: 2026-12-27

## Context

LMB's normal launch performs release/title validation, conflict checks,
settings recovery, locking, runtime selection, and exit propagation. Directly
starting `larp.exe` from Sobia would duplicate or bypass those moving parts.
The official launcher UI is visually unwanted. It also uses VRR for its own
UI, which on OLED displays can disturb gamma and produce brightness flicker.
That reported flicker is an LMB launcher problem, not a game-runtime problem.

## Decision

Start `larp-launcher.exe --play` with the LMB root as the current directory and
no visible native UI, then wait for that child and propagate a clear status to
Sobia. Use the official `--play` mode for normal launches. Do not start the
game during discovery or automated tests.

## Consequences

- Sobia remains a layer rather than a runtime reimplementation.
- A prepared LMB install and its official launcher are required.
- The native launcher process remains behind the scenes; its window and custom
  graphics UI are not shown.
- Launch failures depend partly on LMB's messages, so Sobia must surface its
  logs clearly.
- The reported VRR flicker comes from the launcher UI's use of VRR, not the
  game. Whether avoiding that UI fully removes the OLED gamma symptom still
  needs real-hardware verification; Sobia's own window should be checked at
  the same time.
