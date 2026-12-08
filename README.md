# Emberline

A desktop app that turns any photo, drawing, logo or name into a file that
engraves well on the first try. Emberline prepares the artwork; xTool Studio
still runs the laser.

By DarkstarDEV. Windows first, macOS (Apple Silicon) second.

## Status

Nothing is built yet. The project starts from two documents:

- [`docs/brief.md`](docs/brief.md) — what Emberline is, the machine it targets,
  features, architecture, testing and the build plan.
- [`docs/kickoff-prompts.md`](docs/kickoff-prompts.md) — the prompts for each
  Claude Code session. Run Phase 0 alone and merge it before starting the six
  Phase 1 sessions.

## Working rules

- One feature branch per workstream, merged to `main` by pull request.
- Every feature ships with tests.
- The shipped app makes no network calls.
