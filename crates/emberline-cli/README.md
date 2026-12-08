# emberline-cli

Emberline from the command line: every engine feature, with no window and no
laser. It is a product in its own right, and it is how the engine is tested
headlessly (brief section 6).

```
emberline-cli [--profile <FILE>] [--json] <COMMAND>
```

| Command | What it does | State |
|---|---|---|
| `trace` | raster to clean vector | stub until workstream 1 |
| `photo` | photo to laser dots | stub until workstream 2 |
| `geom` | object geometry and fit checks | stub until workstream 3 |
| `text` | names and text as outlines | stub until workstream 4 |
| `sim` | burn preview, calibration cards, logbook | stub until workstream 5 |
| `export` | SVG, PNG and the job sheet | stub until Phase 2 |
| `profile show` | the machine profile in use | works |
| `profile check <FILE>` | is this profile file valid? | works |
| `materials` | the built-in materials | works |
| `job example` | an example job document | works |
| `job check <FILE>` | check a job against the machine; show its pixel grid | works |

## Conventions

- Results go to standard output; messages and errors go to standard error.
- `--json` prints the result as JSON, and errors as JSON too
  (`{ "kind", "message", "problems" }`).
- `--profile <FILE>` uses a machine profile other than the built-in xTool S1.
  `profile show --json > my-machine.json` makes a file to start from.
- Exit status: 0 success; 1 failure (a file could not be opened, or is not
  the kind of file expected); 2 invalid input (a bad argument, or a file of
  the right kind with a missing or unknown key or a value out of range); 3
  not implemented yet.
- A stub takes its first argument that is not a shared option, and
  everything after it, as its own. So until a subcommand is built, `--json`
  and `--profile` go before it or directly after it.

## Layout

```
src/main.rs               parse, run, report, exit
src/cli.rs                the shared options and the list of subcommands
src/context.rs            the shared options, resolved
src/exit.rs               exit statuses
src/commands/<name>.rs    one subcommand: its `Args` and its `run`
tests/<name>.rs           that subcommand's tests, run against the real binary
tests/common/mod.rs       helpers for those tests
```

## Filling in a stub

A workstream implements its subcommand by replacing two files and touching
nothing else here:

1. `src/commands/<name>.rs`: replace `Args` with the real arguments and `run`
   with the real work. `run` gets the resolved `Context` (the machine profile
   and whether to print JSON) and returns `ember_core::Result<()>`.
2. `tests/<name>.rs`: replace the stub tests with tests of the real command.

The engine crate is already a dependency, and `ember-fixtures` a
dev-dependency.
