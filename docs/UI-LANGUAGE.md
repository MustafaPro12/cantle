# Writing UIs in Cantle (`std.ui`)

Cantle can describe a user interface in Cantle code itself. A program imports
`std.ui`, creates an app, declares signals, builds widgets and mounts a tree.
The same program can then be rendered headlessly to a **PNG**, **SVG** or
**HTML** file, or shown in a **real native window** with working clicks,
typing, toggles and sliders.

```cantle
use std.ui

fn main() {
    let app = ui.app(480.0, 320.0)
    let count = ui.signal(app, 0)
    ui.mount(app, ui.column()
        .fill()
        .padding(24.0)
        .gap(12.0)
        .child(ui.title("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}").font_size(40.0).bold())
        .child(ui.button("+1").id("inc").on_click(app, || {
            ui.add(app, count, 1)
        })))
    ui.run(app)
}
```

```sh
cantle ui run counter.cnt --screenshot counter.png     # headless PNG, no display needed
cantle ui run counter.cnt --app                        # native window
cantle ui run counter.cnt --screenshot dark.png --theme dark --size 640x400
```

There is no separate markup language to learn: interfaces use the same
functions, closures, `if`/`else`, `for` loops and lists as the rest of Cantle.
`std.ui` is implemented by the interpreter
(`compiler/crates/cantle-interp/src/ui.rs`) and drawn by the bridge crate
`cantle-ui-lang` (`ui/crates/cantle-ui-lang`), which turns the scene into
`cantle-ui` elements and renders them with Cantle UI's own rasterizer, SVG
exporter, HTML exporter and window backend.

## Quick start

1. Write a `.cnt` file that starts with `use std.ui`.
2. Create the app with `ui.app(width, height)` (defaults to 800 × 600).
3. Declare signals with `ui.signal(app, initial)`.
4. Build widgets (`ui.column()`, `ui.text(...)`, `ui.button(...)`, …) and chain
   methods on them (`.gap(12.0)`, `.padding(24.0)`, `.child(...)`).
5. Mount the tree with `ui.mount(app, root)` and call `ui.run(app)`.
6. Run it:

```sh
cantle ui run examples/ui/counter.cnt --screenshot counter.png
cantle ui run examples/ui/counter.cnt --screenshot dark.png --theme dark
cantle ui run examples/ui/dashboard.cnt --app
cantle ui run examples/ui/settings                       # a project directory
cantle ui render examples/ui/login.cnt -o login.png --svg login.svg --html login.html
```

## The `cantle ui` command

```text
cantle ui run <file.cnt|dir> [options] [-- args...]
cantle ui render <file.cnt|dir> -o out.png [options] [-- args...]
cantle ui --help
```

- A **file** is a `.cnt` program; `-` reads the program from standard input.
- A **directory** is a Cantle project: its `Cantle.toml` `entry` is run.
- `run` opens a native window unless `--screenshot` (or `--svg`/`--html`) is
  given; `render` is always headless and requires an output.
- Arguments after `--` are passed to the program as its command-line
  arguments.

| Option | Meaning |
| --- | --- |
| `--screenshot <out.png>` | Render the interface to a PNG file (headless, no display needed) |
| `-o`, `--out <out.png>` | Alias for `--screenshot` |
| `--svg <out.svg>` | Also write the interface as an SVG document |
| `--html <out.html>` | Also write a standalone HTML page (inline SVG) |
| `--theme <spec>` | Override the theme: `light`, `dark`, `from_seed:#rrggbb`, `from_seed_light:#rrggbb`, `from_seed_dark:#rrggbb` |
| `--size <WxH>` | Override the logical size, for example `800x600` |
| `--scale <n>` | Pixel scale of the PNG (default `1`; `2` = retina, `0.5` = half) |
| `--app` | Also open the native window when `--screenshot` is given |
| `-h`, `--help` | Print help |

Exit codes: `0` rendered and/or the window closed normally, `1` runtime error,
no interface was created or no window could be opened, `2` usage error or the
file could not be read.

Without a display server (CI, servers, containers) `cantle ui run file.cnt`
still runs the program; opening the window then fails with
`error: cannot open a window: ...` and a hint to use `--screenshot`.

## Program structure

### The app

| Function | Description |
| --- | --- |
| `ui.app([width, height])` | Create an app and make it the current app. Default 800 × 600, theme `light`. Returns an app handle. |
| `ui.theme(app, spec)` | Set the theme: `"light"`, `"dark"`, `"from_seed:#hex"`, `"from_seed_light:#hex"` or `"from_seed_dark:#hex"`. |
| `ui.window_title(app, text)` | Title of the native window. |
| `ui.size(app, width, height)` | Change the logical size. |
| `ui.mount(app, root)` / `ui.update(app, root)` | Attach (or replace) the widget tree. Both do the same. |
| `ui.run(app)` | Mark the app for interactive display. Under `cantle ui run` the window opens after `main` returns; under `cantle run` a note explains that a window needs `cantle ui run`. |
| `ui.screenshot(app, path[, scale])` | Render the current tree to a PNG from inside the program (needs the Cantle UI renderer, i.e. `cantle ui run`). |
| `ui.export_svg(app, path)`, `ui.export_html(app, path)` | Write SVG / HTML from inside the program. |
| `ui.outline(app)` | Return a text outline of the tree (widgets, text, signal values, ids) — handy for tests and debugging. |

**The current app.** Widget constructors do not take an app argument: they
belong to the most recently created app (`ui.app(...)`). This keeps view code
short; create the app before building widgets.

### Signals

A signal is a named value that widgets and text can be bound to.

| Function | Description |
| --- | --- |
| `ui.signal(app, initial)` | Create a signal. The initial value sets its type: `Int`, `Float`, `String` or `Bool`. |
| `ui.get(app, sig)` | Read the current value. |
| `ui.set(app, sig, value)` | Replace the value. |
| `ui.add(app, sig, delta)` | Add to an `Int` or `Float` signal. |
| `ui.toggle(app, sig)` | Flip a `Bool` signal. |

Bound widgets (`text_input`, `text_area`, `checkbox`, `switch`, `slider`,
`dropdown`, `tabs`, `segmented`) write their value back into their signal
whenever the user changes them, then call the widget's `on_change` callback.

Text can show a signal through `ui.bound(app, sig, template)` or
`.bind(app, sig)` on any text widget. The placeholder `{v}` in the template is
replaced by the signal value, so `ui.bound(app, count, "Count: \{v\}")` shows
`Count: 3`. Because Cantle itself interpolates `{...}` in string literals, a
literal `{v}` is written `\{v\}`; `{{` and `}}` produce literal braces.

## Widgets

All constructors below belong to the current app. Signal widgets find their
app from the signal itself.

### Layout

| Function | Description |
| --- | --- |
| `ui.column()`, `ui.row()` | Vertical / horizontal stacks. Children are laid out with `.gap(...)`, `.padding(...)`, `.align(...)`, `.justify(...)` and `.grow(...)`. |
| `ui.stack()` | Overlapping layers. |
| `ui.grid(columns[, gap])` | Grid with 1–24 equal columns. |
| `ui.card()` | Rounded, bordered surface with a shadow — the standard panel. |
| `ui.scroll()` | Scrollable container. |
| `ui.spacer()` | Flexible empty space that pushes siblings apart. |
| `ui.divider()`, `ui.vdivider()` | Horizontal / vertical separator line. |

### Text

| Function | Description |
| --- | --- |
| `ui.display(text)` | Largest display type. |
| `ui.title(text)` | Page title. |
| `ui.heading(text)` | Section heading. |
| `ui.subheading(text)` | Sub-section heading. |
| `ui.text(text)` | Body text. |
| `ui.label(text)` | Small form label. |
| `ui.caption(text)` | Muted helper text. |
| `ui.overline(text)` | Small uppercase label above a title. |
| `ui.bound(app, sig, template)` | Text bound to a signal; `{v}` is replaced by its value. Any text widget also accepts `.bind(app, sig)`. |

### Controls

| Function | Description |
| --- | --- |
| `ui.button(label)` | Button. `.variant("primary" \| "secondary" \| "soft" \| "ghost" \| "danger")`, `.with_icon(name)`, `.disabled(bool)`, `.on_click(...)`. |
| `ui.icon_button(icon, label)` | Square icon-only button; `label` is its accessibility text. |
| `ui.text_input(sig[, placeholder])` | Single-line text field bound to a `String` signal. `.on_submit(...)` fires on Enter. |
| `ui.text_area(sig[, rows])` | Multi-line text field (default 4 rows). |
| `ui.checkbox(sig, label)` | Checkbox bound to a `Bool` signal. |
| `ui.switch(sig, label)` | Toggle switch bound to a `Bool` signal. |
| `ui.slider(sig, min, max[, step])` | Slider bound to an `Int` or `Float` signal. |
| `ui.dropdown(sig, options)` | Dropdown bound to an `Int` signal holding the selected index. |
| `ui.tabs(sig, labels)` | Tab bar; the signal holds the active tab index. |
| `ui.segmented(sig, labels)` | Segmented control; the signal holds the selected index. |

### Display

| Function | Description |
| --- | --- |
| `ui.progress(value)` | Progress bar, `0.0`–`1.0`. `.tone(...)` sets its colour. |
| `ui.badge(label[, tone])` | Small pill label. Tones: `neutral`, `accent`, `success`, `warning`, `danger`. |
| `ui.alert(title)` | Callout box; the message goes in `.hint(text)`, the colour in `.tone(...)`. |
| `ui.avatar(initials[, size])` | Circular avatar with initials (default 40 px). |
| `ui.image(width, height[, label])` | Image placeholder of the given size (Cantle UI does not decode image files; see Limitations). |
| `ui.icon(name[, size])` | One of the built-in vector icons (default 18 px); `.color(...)` tints it. |
| `ui.spinner([size])` | Activity spinner (default 20 px). |
| `ui.sparkline(values[, width, height])` | Line chart of a `List<Float>` (default 160 × 44); `.tone(...)` or `.color(...)` tints it. |

### Icons

`plus`, `minus`, `check`, `x`, `chevron-down`, `chevron-up`, `chevron-right`,
`chevron-left`, `arrow-right`, `arrow-up`, `arrow-down`, `arrow-up-right`,
`search`, `info`, `bell`, `user`, `home`, `settings`, `chart`, `trend-up`,
`calendar`, `star`, `menu`, `trash`, `edit`, `mail`, `lock`, `grid`, `layers`,
`sparkles`, `folder`, `eye`, `cpu`, `database`, `globe`, `sun`, `moon`,
`image`, `filter`, `refresh`, `play`, `download`, `dots`, `shield`, `code`,
`clock`, `check-circle`, `alert-circle`, `shield-check`, `send`, `paperclip`,
`smile`, `target`.

## Chain methods

Every widget returns an element handle; chain methods change the element and
return the same handle, so calls can be nested freely.

### Layout and box

| Method | Description |
| --- | --- |
| `.child(element)` | Append one child (containers only). |
| `.children(list)` | Append a list of children. |
| `.gap(px)` | Space between children. |
| `.padding(px)`, `.padding_xy(x, y)`, `.padding_each(top, right, bottom, left)` | Inner spacing. |
| `.margin(px)` | Outer spacing. |
| `.width(px)`, `.height(px)`, `.min_width(px)`, `.max_width(px)`, `.min_height(px)`, `.max_height(px)` | Fixed sizes and limits. |
| `.grow([n])` | Let the element take a share of the free space along the parent's main axis (default `1.0`). |
| `.fill_width()`, `.fill_height()`, `.fill()` | Take all available width / height / both. |
| `.align("start" \| "center" \| "end" \| "stretch")` | Align children on the cross axis. |
| `.align_self("start" \| "center" \| "end" \| "stretch")` | Override the parent's cross-axis alignment for this element. |
| `.justify("start" \| "center" \| "end" \| "space_between")` | Distribute children on the main axis. |

### Appearance

| Method | Description |
| --- | --- |
| `.background(color)` | Fill colour. |
| `.color(color)` | Foreground colour: text, icon, sparkline. |
| `.radius(px)` | Corner radius. |
| `.border(width[, color])` | Border; colour defaults to the theme `border` token. |
| `.shadow("xs" \| "sm" \| "md" \| "lg" \| "xl")` | Drop shadow. |
| `.opacity(0.0–1.0)` | Element opacity. |
| `.font_size(px)` | Text size. |
| `.weight("regular" \| "medium" \| "bold")`, `.medium()`, `.bold()` | Font weight. |
| `.text_align("left" \| "center" \| "right")` | Horizontal text alignment. |
| `.tone("neutral" \| "accent" \| "success" \| "warning" \| "danger")` | Semantic colour for buttons, badges, alerts, progress bars and sparklines. |
| `.variant("primary" \| "secondary" \| "soft" \| "ghost" \| "danger")` | Button style. |
| `.disabled([bool])`, `.error([bool])`, `.mask([bool])` | State flags (with no argument they mean `true`); `.mask(true)` hides typed text in a text field. |
| `.placeholder(text)` | Placeholder for text fields. |
| `.hint(text)` | Supporting line shown under an alert's title. |
| `.with_icon(name)` | Leading icon for a button. |

### Identity, binding and events

| Method | Description |
| --- | --- |
| `.id("name")` | Give the element a name so callbacks, tests and `ui.click(app, "name")` can find it. |
| `.bind(app, sig)` | Bind a text element to a signal (same as `ui.bound`). |
| `.on_click(app, fn)` | Called when the user clicks (buttons, cards, any element). |
| `.on_change(app, fn)` | Called after a bound control changes its signal. |
| `.on_submit(app, fn)` | Called when Enter is pressed in a text field. |
| `.on_select(app, fn)` | Called with the selected index for `dropdown`, `tabs` and `segmented`. |
| `.on_dismiss(app, fn)` | Called when a dismissible element is closed. |

The app argument is optional: `.on_click(|| { ... })` works too. Callbacks are
closures (`|| { ... }`, `|index| { ... }`) and can read and change variables
captured from the enclosing function.

## Colours and themes

Anywhere a colour is expected you can write:

- a hex colour: `"#rrggbb"` or `"#rrggbbaa"`;
- a named colour: `white`, `black`, `red`, `green`, `blue`, `yellow`,
  `orange`, `purple`, `pink`, `gray`, `teal`, `cyan`, `magenta`, `indigo`,
  `lime`, `amber`, `slate`, `transparent`;
- a **theme token**, which follows the active theme:

`bg`, `surface`, `surface_alt`, `surface_raised`, `border`, `border_strong`,
`text`, `text_muted`, `text_faint`, `accent`, `accent_hover`,
`accent_pressed`, `accent_soft`, `on_accent`, `success`, `success_soft`,
`warning`, `warning_soft`, `danger`, `danger_soft`, `focus_ring`, `shadow`,
`scrim`.

Using tokens instead of fixed colours is what makes one program look right in
both light and dark themes. A theme is `light`, `dark`, or a generated palette
from a seed colour:

```cantle
ui.theme(app, "from_seed:#7c3aed")        // the mode follows the seed's brightness
ui.theme(app, "from_seed_dark:#7c3aed")   // always a dark palette
ui.theme(app, "from_seed_light:#7c3aed")  // always a light palette
```

The theme can also be changed at run time, for example from a switch (see the
counter example), and overridden from the command line with `--theme`.

## Building dynamic interfaces

A mounted tree is a snapshot. When something changes, build a new tree and call
`ui.update(app, new_root)`. Bound widgets and `ui.bound` text update by
themselves without rebuilding anything; rebuild only when the *structure*
changes (items added or removed, a panel swapped, a message shown).

Cantle has no global mutable state, so the usual pattern is a **render
closure**: a local `var render = || {}` declared before the callbacks, then
filled with a closure that reads the current state and calls
`ui.update(app, ...)`. Every callback changes the state and calls `render()`.

```cantle
use std.ui

fn main() {
    let app = ui.app(420.0, 260.0)
    let draft = ui.signal(app, "")
    var items: List<String> = []

    var render = || {}
    var add = || {}
    add = || {
        let text = ui.get(app, draft).trim().to_string()
        if text.len() > 0 {
            items.push(text)
            ui.set(app, draft, "")
            render()
        }
    }
    render = || {
        var list = ui.column().gap(6.0)
        for i in 0..<items.len() {
            let index = i
            list.child(ui.row().gap(8.0).align("center")
                .child(ui.text(items[index]).grow(1.0))
                .child(ui.icon_button("trash", "Delete").on_click(app, || {
                    items.remove(index)
                    render()
                })))
        }
        ui.update(app, ui.column().fill().padding(24.0).gap(12.0)
            .child(ui.title("Todo"))
            .child(ui.row().gap(8.0)
                .child(ui.text_input(draft, "New task").grow(1.0)
                    .on_submit(app, || { add() }))
                .child(ui.button("Add").on_click(app, || { add() })))
            .child(list))
    }

    render()
    ui.run(app)
}
```

`render` must be declared (`var render = || {}`) before it is assigned,
otherwise the closure cannot capture its own slot. Inside a loop, copy the
loop variable (`let index = i`) so each callback captures its own value.
Callbacks capture variables from the enclosing function, including `var`
bindings, and can change them.

## Events and callbacks

- `on_click` fires on buttons, icon buttons and any element that has the
  handler, including clicks simulated with `ui.click`.
- `on_change` fires after a bound control (`text_input`, `text_area`,
  `checkbox`, `switch`, `slider`, `dropdown`, `tabs`, `segmented`) has written
  its new value into the signal.
- `on_submit` fires when Enter is pressed in a `text_input` (or Ctrl+Enter in a
  `text_area`).
- `on_select` receives the selected index for `dropdown`, `tabs` and
  `segmented`: `.on_select(app, |i| { ... })`.
- `on_dismiss` fires for dismissible elements.

Inside a callback the signal already holds the new value, so
`ui.get(app, sig)` returns what the user just chose.

## Testing interfaces headlessly

The same functions work without a window, which makes interfaces testable in
ordinary Cantle tests (`cantle test`) and in Rust tests:

| Function | Description |
| --- | --- |
| `ui.click(app, "id")` | Simulate a click on the element with that id; runs its `on_click`. |
| `ui.select(app, "id", index)` | Set a dropdown / tabs / segmented element to `index` and run its callbacks. |
| `ui.set_text(app, "id", text)` | Type `text` into a text field and run its callbacks. |
| `ui.submit(app, "id")` | Press Enter in a text field and run its `on_submit`. |
| `ui.outline(app)` | Text outline of the tree: `column`, `text "…"`, `button "…" #id`, signal values. |

```cantle
use std.ui

fn main() {
    let app = ui.app(320.0, 200.0)
    let count = ui.signal(app, 0)
    ui.mount(app, ui.column().padding(16.0).gap(8.0)
        .child(ui.bound(app, count, "Count: \{v\}"))
        .child(ui.button("Add").id("add").on_click(app, || { ui.add(app, count, 1) })))
    ui.click(app, "add")
    ui.click(app, "add")
    assert(ui.get(app, count) == 2, "two clicks add two")
    assert(ui.outline(app).contains("Count: 2"), "the bound text shows the value")
}
```

From Rust, the `cantle-ui-lang` crate exposes the runtime used by the CLI:
`UiRuntime::new(app, interp)`, `sync()`, `dispatch(event)`, `click_id("add")`,
`rect_id("add")`, `frame()`, `save_png(path, scale)`, `svg()`, `html()`,
`all_text()` and `adapter_count()`, plus `screenshot_png`, `export_svg`,
`export_html` and `run_window`.

## Examples

The `examples/ui/` directory contains complete programs and their rendered
screenshots in `examples/ui/screenshots/`:

| Example | What it shows |
| --- | --- |
| `counter.cnt` | App, signals, bound text, buttons, disabled state, theme switch at run time. |
| `todo.cnt` | Text input and `on_submit`, a `List<String>` edited by callbacks, the render-closure pattern, empty state. |
| `login.cnt` | Form validation, masked password field, error alert, success state, two-column layout. |
| `dashboard.cnt` | Sidebar, header, tabs, segmented control, grid of stat cards, sparklines, progress bars, badges, alert. |
| `settings/` | A Cantle **project** (`Cantle.toml` + `src/main.cnt`): tabs that swap panels, switches, dropdown, slider, text area, save alert. |

### Counter

```cantle
use std.ui

fn view(app: Int, count: Int, dark: Bool) -> Int {
    ui.column()
        .fill()
        .align("center")
        .justify("center")
        .padding(32.0)
        .child(ui.card()
            .width(400.0)
            .padding(32.0)
            .gap(14.0)
            .align("center")
            .child(ui.overline("CANTLE UI · STD.UI").color("accent"))
            .child(ui.title("Counter"))
            .child(ui.bound(app, count, "\{v\}")
                .font_size(64.0)
                .bold()
                .color("accent")
                .text_align("center"))
            .child(ui.row()
                .gap(10.0)
                .justify("center")
                .child(ui.button("−1")
                    .id("dec")
                    .variant("secondary")
                    .on_click(app, || { ui.add(app, count, -1) }))
                .child(ui.button("+1")
                    .id("inc")
                    .on_click(app, || { ui.add(app, count, 1) }))
                .child(ui.button("Reset")
                    .id("reset")
                    .variant("ghost")
                    .disabled(count == 0)
                    .on_click(app, || { ui.set(app, count, 0) })))
            .child(ui.divider())
            .child(ui.switch(dark, "Dark theme")
                .id("dark")
                .on_change(app, || {
                    if ui.get(app, dark) {
                        ui.theme(app, "dark")
                    } else {
                        ui.theme(app, "light")
                    }
                })))
}

fn main() {
    let app = ui.app(560.0, 520.0)
    ui.window_title(app, "Counter — Cantle UI")
    let count = ui.signal(app, 0)
    let dark = ui.signal(app, false)
    ui.mount(app, view(app, count, dark))
    ui.run(app)
}
```

### Sign-in form (excerpt)

```cantle
let app = ui.app(900.0, 620.0)
let email = ui.signal(app, "")
let password = ui.signal(app, "")
let error = ui.signal(app, "")

var render = || {}
var sign_in = || {}
sign_in = || {
    let mail = ui.get(app, email).trim().to_string()
    if mail.len() == 0 {
        ui.set(app, error, "Enter your email address.")
    } else if !mail.contains("@") {
        ui.set(app, error, "That does not look like an email address.")
    } else if ui.get(app, password).len() < 8 {
        ui.set(app, error, "The password needs at least 8 characters.")
    } else {
        ui.set(app, error, "")
    }
    render()
}
render = || {
    let failed = ui.get(app, error).len() > 0
    var form = ui.card().width(400.0).padding(32.0).gap(12.0)
    form.child(ui.title("Welcome back"))
    if failed {
        form.child(ui.alert("Could not sign in").tone("danger").hint(ui.get(app, error)))
    }
    form.child(ui.text_input(email, "you@example.com").id("email").error(failed))
    form.child(ui.text_input(password, "At least 8 characters")
        .id("password")
        .mask(true)
        .on_submit(app, || { sign_in() }))
    form.child(ui.button("Sign in").id("signin").fill_width().on_click(app, || { sign_in() }))
    ui.update(app, ui.column().fill().align("center").justify("center").padding(32.0).child(form))
}
render()
ui.run(app)
```

### Settings project (excerpt)

```cantle
let tab = ui.signal(app, 0)
let dark = ui.signal(app, false)
let language = ui.signal(app, 0)

var render = || {}
render = || {
    var panel = ui.column().fill_width().gap(4.0)
    if ui.get(app, tab) == 0 {
        panel.child(ui.heading("General"))
        panel.child(ui.dropdown(language, ["English", "Deutsch"]).width(180.0))
    } else {
        panel.child(ui.heading("Appearance"))
        panel.child(ui.switch(dark, "Dark theme").id("dark").on_change(app, || {
            if ui.get(app, dark) { ui.theme(app, "dark") } else { ui.theme(app, "light") }
        }))
    }
    ui.update(app, ui.column().fill().padding(28.0).gap(18.0)
        .child(ui.title("Settings"))
        .child(ui.tabs(tab, ["General", "Appearance"]).id("tabs").on_change(app, || { render() }))
        .child(ui.card().fill_width().padding(24.0).child(panel)))
}
render()
ui.run(app)
```

## Limitations

- **No global mutable state.** Callbacks capture local variables of the
  function that builds them. For state that lives across rebuilds use signals,
  or a `var` captured by the callbacks as shown above. A closure cannot refer
  to itself inside its own initializer — declare `var render = || {}` first.
- **Text is rendered with Cantle UI's built-in font rasterizer**; there is no
  system font fallback, and glyphs outside the bundled font's coverage are
  drawn as placeholder boxes.
- **Images are placeholders.** `ui.image` draws a labelled frame; Cantle UI
  does not decode PNG/JPEG files, so there is no bitmap loading.
- **SVG and HTML output are static snapshots** of the current tree: they show
  the interface but are not interactive. Interactivity (clicks, typing,
  toggles, sliders) needs the native window (`--app`).
- **A window needs a display.** On a headless machine use `--screenshot`,
  `--svg` or `--html`; `cantle ui run file.cnt` without them exits with code 1
  and explains this.
- **One app per program is the supported case.** Several apps can be created,
  but widgets without an app argument always attach to the most recent one.
- **Templates use `{v}`.** Write it as `\{v\}` in a normal Cantle string
  literal because `{...}` is Cantle's own interpolation syntax.
- **The native window opens after `main` returns.** Code after `ui.run(app)`
  still runs before the window appears; put interactive logic in callbacks.
- **`cantle run` does not draw.** Without the Cantle UI host, `ui.run` only
  prints a note; use `cantle ui run` for rendering and windows.

## Related

- `compiler/crates/cantle-interp/src/ui.rs` — the `std.ui` module in the interpreter.
- `ui/crates/cantle-ui-lang` — the bridge that builds `cantle-ui` elements, renders PNG/SVG/HTML and opens the window.
- `compiler/crates/cantle-cli/src/ui.rs` — the `cantle ui` command.
- `examples/ui/` — runnable examples and screenshots.
