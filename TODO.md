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

- [ ] **Server:** the port is hardcoded to 3000 in both `server.rs` and
      `livereload.js`. Add `--port`/`--open` and derive the WebSocket URL from
      `location.host`.
- [ ] **Livereload:** inject the script automatically instead of requiring the
      `is_dev` block in the template. Push build errors over the socket as an
      overlay; the `shutdown` message is handled in JS but never sent.
- [ ] **Error messages:** "Could not render", "Could not find template" and
      "Missing frontmatter in content" carry no file name. Typst errors are
      `{:?}` dumps without line or span, and warnings go to `eprintln!` instead
      of `tracing`.
- [ ] **`serve`:** it doesn't build and doesn't serve the precompressed files,
      though `ServeDir` supports `precompressed_br/gzip/zstd`.
- [ ] **Docs:** the README has no usage section, so the Lua API, frontmatter
      fields, `[page].html` layouts and `_` partials are only discoverable from
      source.
- [ ] **Dead code:** `_from_path`, `_filename`, `_extension`, `_deserialize`,
      `Template`'s wrapper struct, the unused `ValueEnum` on `BuildMode`, and
      the duplicated bodies of `typst_frontmatter` and `render_typst`.

## Missing features

- [ ] **Custom frontmatter:** fields are fixed, so there is no `draft`, `tags`
      or arbitrary `extra` data.
- [ ] **Data files:** `:watch("data/*.json")` exists, but nothing can load data
      into templates.
- [ ] **Feeds:** `PageSummary` has no body or rendered content, so a full-text
      Atom/RSS feed is not possible.
- [ ] **Typst assets:** only same-directory `_*.typ` files resolve, so there
      are no images, subfolders or packages, and `datetime.today()` returns
      none.
- [ ] **Smaller gaps:** pagination and taxonomies, configurable browser
      targets, source maps, and a `check` or `clean` command.
