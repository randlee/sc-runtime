# Requirement: `StandardLayers` enforces one layer order

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0010: `StandardLayers` enforces one layer order

**Status:** Active  

### Requirement Statement

This item covers `StandardLayers`, the stack products use
([ADR-CFG-0005](../adr/ADR-CFG-0005.md)).

Definitions: `StandardLayers` is the builder type of `sc-config` that
products load configuration with; a method written with a leading dot and
no owner is a method of `StandardLayers`. The standard slots are
`Defaults`, `System`, `User`, `Project`, `Local`, `Env` and `Flags`, and a
slot is one of them. Slot order is that order, lowest first: a value from a
later slot replaces the value of the same key from an earlier slot. The
slot methods are the seven methods of `StandardLayers`, one per standard
slot: `.defaults(value)`, `.system()`, `.user()`, `.project()`,
`.local()`, `.env(prefixes)`, `.flags(value)`; a slot is called when its
slot method is called. `self` is the `StandardLayers` value a method is
called on and `Self` is the type `StandardLayers`. Call order is the order in which the consumer calls
methods. `prefixes` is the consumer's list of literal env prefixes, one
per product (REQ-CFG-0006 item 4), and list order is the order of the items
in a list the consumer gives, which for files is the order of `products`. An alias maps one exact variable name to a
key path (REQ-CFG-0006). `Layers` is the layered engine of REQ-CFG-0005 and
`LayerSource` is the public source trait of REQ-CFG-0005. The stack is the
`Layers` that holds the sources of the called slots and the inserted
consumer sources; to build the stack is to create that `Layers`. A consumer
source is a `LayerSource` that the consumer passes to `.insert`. A context
is a `StandardContext`; `family`, `products` and `environment` are the
three arguments of `StandardContext::new`, `<family>` is the name given as
`family`, `<product>` is one of the names given as `products`, and the
context's environment is `environment`. `.with_home(dir)`,
`.with_system_dir(dir)`, `.with_project_root(dir)` and
`.with_home_var(name)` are methods of `StandardContext`. The home dir, the
system dir and the project root are the directories of a context, each not
set until `.with_home(dir)`, `.with_system_dir(dir)` or
`.with_project_root(dir)` sets it; `<project_root>` is the project root.
The home variable is the variable that relocates the user folder.
`family.env_prefix()` is the env prefix of the family, which
`AppName::env_prefix` computes (REQ-CFG-0002). `<home>` is the value of
`USERPROFILE` on Windows and of `HOME` elsewhere, from the context's
environment. A slot's folder is the folder the slot reads files from: the
System folder for `System`, the User folder for `User`, the Project folder
for `Project` and the Local folder for `Local`. A stem is a file name
without its extension, and `<ext>` is the extension. An optional
`FileSource` is a `FileSource`, the file source of REQ-CFG-0006, with
`.optional()` called, so an absent file contributes nothing.
`FileSource::accepts` limits a file to the given key paths (REQ-CFG-0006).
A tool is a product, and `<tool>` is the name of that product.

**MUST statements:**

- The variants of the public enum `Slot` (`#[non_exhaustive]`) MUST be the
  standard slots.
- `StandardLayers` MUST have the constructor
  `StandardLayers::new(ctx: StandardContext)`.
- `StandardLayers` MUST have every slot method.
- Every slot method MUST take `self`.
- Every slot method MUST return `Self`.
- The `prefixes` MUST be applied in list order.
- Aliases MUST apply after all of the `prefixes`.
- Calling a slot method again MUST replace the earlier call of that slot
  method.
- Slots MUST load in slot order, whatever the call order of the slot
  methods.
- `StandardLayers` `.load::<T>()` MUST build the stack.
- `StandardLayers` `.resolve()` MUST build the stack.
- `StandardLayers` `.load::<T>()` MUST return what `Layers::load::<T>()`
  returns for the stack (REQ-CFG-0005).
- `StandardLayers` `.resolve()` MUST return what `Layers::resolve()`
  returns for the stack (REQ-CFG-0005).
- `.insert(above: Slot, source: impl LayerSource + 'static)` MUST add a
  consumer source directly above the named slot.
- Consumer sources inserted above the same slot MUST apply in call order.
- `StandardContext::new(family: AppName, products: Vec<AppName>,
  environment: Vec<(OsString, OsString)>)` MUST supply `<family>`, the name
  of the folder, from `family`.
- `StandardContext::new` MUST supply each `<product>`, the name of a file,
  from `products`.
- `.with_home(dir)` MUST set the home dir to `dir`.
- `.with_system_dir(dir)` MUST set the system dir to `dir`.
- `.with_project_root(dir)` MUST set the project root to `dir`.
- `.with_home_var(name: impl Into<String>)` MUST set, verbatim, the name of
  the variable that relocates the user folder.
- The default name of the variable that relocates the user folder MUST be
  `family.env_prefix()` with its trailing `__` replaced by `_HOME`
  (`sc-agent` gives `SC_AGENT_HOME`).
- The System folder MUST be the system dir.
- When `with_home(dir)` is set, the User folder MUST be `dir`.
- When `with_home(dir)` is not set and the home variable is set and
  non-empty in the context's environment, the User folder MUST be the value
  of the home variable.
- When `with_home(dir)` is not set and the home variable is unset or empty
  in the context's environment, the User folder MUST be
  `<home>/.<family>/`.
- The Project folder MUST be `<project_root>/.<family>/`.
- The Local folder MUST be `<project_root>/.<family>/`.
- A slot whose folder is not set MUST read nothing.
- In every folder, the `<product>.<ext>` files MUST be read in list
  order.
- In every folder, the `<product>.local.<ext>` files MUST be read in list
  order.
- In every folder, every `<product>.local.<ext>` file MUST be read after
  every `<product>.<ext>` file.
- For each stem, `<ext>` MUST be the extension of the file that the
  `StandardLayers` look-up of [REQ-CFG-0011](REQ-CFG-0011.md) item 5 finds
  for that stem.
- `<product>` and `<product>.local` MUST be different stems.
- In the project folder the `<product>.<ext>` files MUST belong to the
  `Project` slot.
- In the project folder the `<product>.local.<ext>` files MUST belong to
  the `Local` slot.
- Every file read from the system folder MUST belong to the `System` slot.
- Every file read from the user folder MUST belong to the `User` slot.
- Every file MUST be an optional `FileSource`.
- `.accepts(product, paths)` MUST apply `FileSource::accepts` to the files
  of the named product in every slot.
- `.accepts(product, paths)` MUST ignore a product not in the context.
- `.alias(variable, path)` MUST add an alias to the `Env` slot.
- Calling `.alias(variable, path)` MUST fill the `Env` slot even when
  `.env` is not called.

**MUST NOT statements:**

- A slot not called MUST NOT be loaded.
- There MUST NOT be a way to reorder slots.
- The home variable MUST NOT be applied as an environment override,
  whatever the env prefixes.
- `StandardLayers` MUST NOT append anything to a `with_home(dir)` value
  used as the User folder.
- `StandardLayers` MUST NOT append anything to a home variable value used
  as the User folder.
- There MUST NOT be a per-tool sub-folder: a tool's file is
  `<project_root>/.<family>/<tool>.<ext>`, for example
  `.sc/plan-anchor.yaml` with family `sc` and product `plan-anchor`.

### Rationale

Applying the `prefixes` in list order makes a later prefix win. Reading the
`<product>.local.<ext>` files after the `<product>.<ext>` files makes a
local file win. Because `<product>` and `<product>.local` are different
stems, `settings.yaml` beside `settings.local.json` is allowed.

If each product picks its own order and paths, products built on
`sc-config` behave differently. One builder with fixed slots and
consumer-given names (family, products, env prefix, aliases) makes them
behave the same and keeps the folder layout `~/.<family>/<product>.<ext>`
that sc-agent uses. The owner ruled on 2026-11-28 that consumers move their
files into this layout, so there is no per-tool sub-folder.

### Success Criteria

Tests use temporary directories passed with `with_home`,
`with_system_dir` and `with_project_root`.

1. A value set in every slot resolves to the `Flags` value; with `Flags`
   removed, to `Env`; and so on down to `Defaults`. Calling the slot
   methods in reverse order gives the same result.
2. `.flags(a)` then `.flags(b)` resolves to `b`.
3. A source inserted above `Slot::User` overrides the user file and is
   overridden by the project file.
4. With family `sc-agent` and products `[sc-agent, decidr]`,
   `decidr.json` overrides `sc-agent.json` in the same folder, and
   `decidr.local.json` in the project folder overrides both.
5. An unset system dir, home or project root reads nothing for that slot.
6. `.accepts("decidr", [["model"]])` with `decidr.json` holding `log_root`
   returns `UnknownKey`.
7. `.env(["A_", "B_"])` with `A_X=1` and `B_X=2` gives `x` = `2`.
8. With no `with_home` and `HOME` (or `USERPROFILE` on Windows) set to a
   temporary directory in the context's environment, `.user()` reads
   `<home>/.<family>/`. With `SC_AGENT_HOME` also set to another temporary
   directory, `.user()` reads that directory instead, and with
   `.with_home_var("ATM_HOME")` it reads the directory named by
   `ATM_HOME`. With `with_home(dir)` also set, it reads `dir`. With prefix
   `SC_AGENT_` and `SC_AGENT_HOME` set, the result has no `home` key.
9. `.alias("SC_PROJECT", ["project"])` with no `.env` call and
   `SC_PROJECT=p` gives `project` = `"p"`. With `.env(["SC_AGENT_"])` also called and
   `SC_AGENT_PROJECT=q`, `project` is still `"p"`: aliases apply after the
   prefixes, whatever the call order.
