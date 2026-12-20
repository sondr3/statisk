# TODO

Findings from a read-through of the crate. They come from reading the code plus
the minijinja and `ignore` sources; the binary was not run.

## Where to start

1. Surface build errors in dev and fix `completion`; both are one-line changes.
2. Compile Typst once per page and cache the HTML.
3. Make `statisk.copy` real or remove it, and fix the hidden-file and
   path-collision issues alongside.
4. Add custom frontmatter fields, which unlocks drafts, tags and feeds.

## Likely bugs

- [x] **`statisk completion <shell>` needs a site.** Completions are now
      printed before the config is loaded.
- [x] **Build errors are hidden in dev.** The full error chain is logged at
      `error`.
- [x] **`statisk.copy()` does nothing.** Copy outputs now decide what is
      copied; `public/` is no longer copied implicitly. Files land relative to
      the glob's literal base directory, and `:out("dir")` puts them under a
      directory in the output.
- [x] **Dotfiles in `public/` are dropped.** The copy walker includes hidden
      files (but skips `.git` and the output directory).
- [x] **Typst pages ignore their directory.** The URL scheme is unchanged
      (`content/<dir>/a.typ` is still `/a/`); any two pages sharing an output
      path are now a build error naming both sources.
- [x] **Assets are flattened.** Assets keep their path below `css/` and `js/`,
      and `get_asset('sub/a.css')` takes and returns that relative path.
- [x] **JS parse errors are swallowed.** `minify::js` fails with the parser's
      errors and the file name. Only optimized builds parse JS.
- [x] **Autoescape is inconsistent.** Pages and layouts render as named
      templates, so `.html` and `.xml` escape values with minijinja's built-in escaping (`/` becomes `&#x2f;`).
      `content` is marked safe.
- [x] **`statisk.lua` is not watched.** A change reloads the config, templates,
      site and watcher. A changed `out_dir` still needs a restart to be served.
- [ ] **Typst pages cannot set `created` or `last_modified`.** The fields only
      deserialize from a TOML datetime, so both `"2026-01-05"` and
      `datetime(year: 2026, month: 1, day: 5)` in Typst frontmatter fail with
      "expected a TOML datetime". The example posts use `extra.date` instead.
- [ ] **`:each` gets pages in directory-walk order.** `expand` in
      `src/site.rs` calls the Lua function before `sort_pages`, so the order
      of `pages` depends on the file system and can differ between macOS and
      Linux. The example config sorts the posts itself.

## Performance

- [x] **Typst compiles twice per page.** Each document compiles once, giving
      both frontmatter and HTML, and the HTML is cached on `Content`. In dev a
      content change recompiles only the changed files (all of them when a
      `_*.typ` partial changes), and a layout change recompiles nothing.
- [x] **Every CSS/JS body goes into every page context.** `Asset::content` is
      no longer serialized, and the shared context is built once per render
      pass.
- [x] **Page lists are O(n²).** `RenderPass` computes the summaries once and
      caches the filtered list per output.
- [x] **Dev rebuilds do too much.** `_dist` is only wiped by the initial build.
      A rebuild writes assets, public files and pages only when they changed,
      and removes outputs whose source is gone.
- [x] **Compression is sequential.** Files are compressed in parallel with
      `rayon`; `woff2` and the duplicate `css` are gone, and a compressed file
      is only written when it is smaller than the source.
- [x] **The watcher covers the whole root.** Only the source directories and
      the base directories of output globs are watched recursively, plus the
      root itself non-recursively. A directory created after startup is not
      picked up until the config reloads or statisk restarts.

## Ergonomics

- [x] **Server:** `--port` and `--open` are global flags, and the livereload
      script takes the WebSocket address from `location`.
- [x] **Livereload:** the script is injected into every HTML page in dev
      unless the page already loads it. Build errors are shown as an overlay,
      also for a browser that connects while the build is broken, and the page
      reloads when the server comes back. The unused `shutdown` message is
      gone.
- [x] **Error messages:** load and render errors name the source file, a
      missing layout names the layout, and Typst diagnostics are printed as
      `file:line:column: message` with their hints. Typst warnings go through
      `tracing`.
- [x] **`serve`:** it now makes a production build first and serves the
      precompressed files.
- [x] **Docs:** the README has a usage section covering the commands, layout,
      `statisk.lua`, pages and template variables.
- [x] **Dead code:** removed `_filename`, `_extension`, `_deserialize`,
      `Site::new`, `ValueEnum` and `Display` on `BuildMode`. `Template` now
      carries the template name, so it stays.

## Missing features

- [x] **Custom frontmatter:** `extra` holds arbitrary data and is exposed to
      templates and filters. `draft` pages are only built in dev. Unknown
      fields are an error.
- [x] **Data files:** `data` in `statisk.lua` is exposed to templates, and
      Lua files it `require`s are watched. JSON and TOML files cannot be
      loaded yet.
- [x] **Feeds:** entries in `pages` carry the rendered `content` of Typst
      pages. A feed template has to watch the content itself.
- [x] **Typst assets:** pages can read any file in `content/`, including
      images and subfolders, and import packages. `datetime.today()` works.
      A page that only uses `today` is not rebuilt when the date changes.
      `sys.inputs` holds `config`, `data` and `is_dev`.
- [x] **Pagination and taxonomies:** `:each` renders a template once per
      output a Lua function returns.
- [ ] **Smaller gaps:** configurable browser targets, source maps, and a
      `check` or `clean` command.

## Testing

- [x] **Integration tests against the example site:** `tests/example.rs`
      copies `example/` to a temporary directory, builds it with the binary
      and reads the output. The unit tests in `src/site.rs` use their own
      small site and cover rebuilds, dev mode and errors.
