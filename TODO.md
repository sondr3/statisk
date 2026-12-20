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

- [ ] **Typst compiles twice per page.** It runs once for frontmatter and once
      for HTML, each time re-reading the `_*.typ` siblings from disk. Compile
      once, take both from the same `HtmlDocument` and cache the HTML on
      `Content`. A layout-only change would then need no Typst work.
- [ ] **Every CSS/JS body goes into every page context.**
      `assets => Serde(&site.assets)` serializes `content` too
      (`src/templating.rs:111`). Skip that field.
- [ ] **Page lists are O(n²).** `visible_pages` rebuilds every summary and
      calls the Lua filter for every page, per page rendered. Compute summaries
      once per pass and cache the filtered list per output.
- [ ] **Dev rebuilds do too much.** Any CSS, JS, content or public change wipes
      `_dist` and re-renders everything (`create_dest` in `render_site`). In
      dev, asset names are unhashed, so a CSS edit only needs the asset
      rewritten. The wipe also leaves a window where the browser can get 404s.
- [ ] **Compression is sequential.** Three codecs at max level per file;
      `rayon` would parallelize it trivially. It also recompresses `woff2`,
      lists `css` twice, and keeps outputs that are larger than the source.
- [ ] **The watcher covers the whole root.** That includes `_dist`, `.git` and
      `node_modules`; watching only the configured directories and glob bases
      is cheaper.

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
