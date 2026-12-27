# db

A small durable document store for Cantle servers: each collection is one JSON object file, `<dir>/<name>.json`, mapping string keys to arbitrary JSON values. Built on `std.fs` and the `json` package.

```cantle
use db
use json

var todos = match db.open("data", "todos") {
    Ok(d) => d
    Err(e) => {
        std.io.eprintln("cannot open store: {e}")
        std.env.exit(1)
        db.open("/tmp/unreachable", "never")
    }
}

let id = todos.insert(json.object([("title", json.of_string("ship it")), ("done", json.of_bool(false))]))
todos.update(id, json.object([("title", json.of_string("ship it")), ("done", json.of_bool(true))]))
```

## Collections

| Call | What it does |
| --- | --- |
| `db.open(dir, name)` | Opens the collection `name` in `dir`, creating the directory if needed. Returns `Result<Db, String>`. |
| `store.set(key, value)` | Stores `value` (any `json.Json`) under `key`, replacing an old value, and saves. |
| `store.get(key)` | `Option<Json>` for the key. |
| `store.has(key)` | `Bool`. |
| `store.delete(key)` | Removes the key and saves. Returns `Result<Bool, String>`; the bool says whether an entry existed. |
| `store.keys()` | Sorted list of keys. |
| `store.values()` | Values in key order. |
| `store.all()` | A copy of the whole collection as a map. |
| `store.count()` | Number of entries. |
| `store.clear()` | Removes every entry and saves the empty collection. |
| `store.save()` | Writes the collection to disk (mutations already do this). |
| `store.reload()` | Re-reads the file, discarding unsaved in-memory state. |
| `store.path()` | Path of the collection file. |

`set`, `clear`, `save` and `reload` return `Result<Bool, String>`: `Ok(true)` on success, `Err(message)` when the disk write fails. Ignoring the result with `store.set(...)` as a statement is fine.

## Auto-increment ids

| Call | What it does |
| --- | --- |
| `store.insert(value)` | Stores `value` under the next numeric id (one more than the highest numeric key, starting at 1) and returns `Result<Int, String>`. |
| `store.get_at(id)` | `Option<Json>` for a numeric id. |
| `store.update(id, value)` | Replaces the value of an existing id. Returns `Ok(false)` when the id does not exist (nothing is created). |
| `store.delete_at(id)` | Removes a numeric id. |

## Durability and limits

- Every write goes to a hidden temporary file in the same directory and is renamed over the target, so a crash mid-write never leaves a half-written collection. No temporary files are left behind.
- `db.open` refuses a file that is not a JSON object (corrupt or an array) with an error instead of overwriting it; an empty file counts as an empty collection. Collection names may not be empty or contain `/`, `\` or `..`.
- The whole collection lives in memory and is rewritten on every mutation, so keep collections to thousands of entries rather than millions. There is no locking between processes: one server process owns a collection at a time (`reload` picks up outside edits on demand).
- Test suite: 9 tests (`cantle test packages/db/tests`) covering CRUD, persistence across reopen, auto-increment ids, corrupt files, reload and invalid names.
