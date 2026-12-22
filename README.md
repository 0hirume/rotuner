# rotuner

Configure Roblox and Studio with TOML.

```toml
[client]
MasterVolume = 0.5

[studio]
"Studio.Auto Closing Brackets" = true

[[ensure]]
store = "preferences"
path = "LayoutSettings.Docking.*.edit_"
decode = ["xml"]
select = "/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo.rbxm_Rojo 7.8.1']"
under = "/*/Panels/Panel/Panels[Panel[@ID='ideDocDocumentPanel']]"
create = '<Panel ID="edit_user_Rojo.rbxm_Rojo 7.8.1"/>'
```

Close Roblox and Studio, then run `rotuner apply`.

## Commands

| Command                       | Does                          |
| ----------------------------- | ----------------------------- |
| `apply [config.toml]`         | apply a configuration         |
| `check [config.toml]`         | validate without writing      |
| `capture`, `capture --finish` | print what changed in between |
| `export [source]`             | print current settings        |
| `catalog`                     | list settings                 |
| `schema`                      | print the JSON Schema         |

On Linux, `--prefix <directory>` or `ROTUNER_PREFIX` picks a Rosemary prefix.

## Stores

| `store`       | `path`                   |
| ------------- | ------------------------ |
| `client`      | setting name             |
| `playtest`    | setting name             |
| `studio`      | `Class.Setting`          |
| `storage`     | key in `appStorage.json` |
| `preferences` | preference key           |

`*` in a preference path is a wildcard. Escape literal dots with `\`.

## Statements

| Statement            | Meaning                             |
| -------------------- | ----------------------------------- |
| `set = value`        | the value                           |
| `absent = true`      | removed                             |
| `under = "selector"` | a child of that element             |
| `create = "<xml/>"`  | added under it when missing         |
| `under` and `absent` | removed, reopens under that element |

A typed preference value is `{ type = "data", value = "AAEC" }`.

## Selectors

`decode` lists the layers to open (`base64`, then `xml`, `json`, `geometry` or `state`). `select` is a key path for JSON and `/name`, `//name`, `/@attribute` steps for XML. `geometry` holds `maximized` and `full_screen`. `state` holds `toolbars.<name>.shown`.

| Predicate                  | Matches               |
| -------------------------- | --------------------- |
| `[@ID]`                    | has the attribute     |
| `[@ID='Rojo*']`            | attribute value       |
| `[@ID={/path/@attribute}]` | value found elsewhere |
| `[Child]`                  | has the child         |
| `[!...]`                   | negation              |

## Rules

Rules run after every entry. The built-in ones are in [`rules/dock.toml`](rules/dock.toml). A rule under `[rules]` with the same name replaces the built-in one.
