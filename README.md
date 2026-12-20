<h1 align="center">statisk</h1>
<p align="center">
    <a href="https://github.com/sondr3/statisk/actions"><img alt="GitHub Actions Status" src="https://github.com/sondr3/statisk/workflows/pipeline/badge.svg" /></a>
    <a href="https://crates.io/crates/statisk"><img alt="Crates" src="https://img.shields.io/crates/v/statisk" /></a>
</p>

<p align="center">
    <b>A simple and very opinionated static site generator</b>
</p>

- **Simple**: Does what I want and not much else
- **Optimized**: Minifies and compresses all assets
- **Opinionated**: Built for my needs and mostly only my needs

<details>
<summary>Table of Contents</summary>
<br />

- [What and why](#what-and-why)
- [Installation](#installation)
- [Usage](#usage)
- [License](#license)

</details>

# What and why

This is a journey every single developer embarks on... writing a static site
generator. This one is mine, and mine only.

# Installation

1. `cargo install statisk`
2. ???
3. Profit

# Usage

```sh
statisk [dir]          # same as `statisk dev`
statisk dev [dir]      # build, serve on http://localhost:3000 and rebuild on changes
statisk build [dir]    # production build: minified, hashed assets, .gz/.br/.zst
statisk serve [dir]    # production build, then serve it
statisk check [dir]    # production build that writes nothing, fails on errors
statisk clean [dir]    # remove the output directory
statisk completion fish
```

`--port` changes the port, `--open` opens the site in the browser and
`--verbose` logs what each rebuild does. In `dev` the livereload script is
added to every HTML page, and a failed build shows its error in the browser.

## Project layout

```
statisk.lua     configuration
content/        Typst pages
templates/      pages, layouts and partials
css/            stylesheets, bundled with lightningcss
js/             scripts
public/         files copied as they are
_dist/          the built site
```

Files matched by `.gitignore` or `.statiskignore` are skipped. In `css/`, files
starting with `_` are only meant to be `@import`ed and are not built on their
own.

## Configuration

`statisk.lua` returns a table:

```lua
local statisk = require("statisk")

return {
    site = { url = "https://www.example.org", title = "Example site" },
    author = { name = "Test User" },
    config = { out_dir = "_dist" },
    outputs = {
        statisk.copy("public/**"),
        statisk.template("index.html"),
        statisk.template("404.html"),
        statisk.template("sitemap.xml"):filter(function(page)
            return page.kind ~= "XML"
        end),
    },
}
```

`config` can also set `templates`, `public`, `css`, `js` and `content`, and
two options for production builds:

- `browsers` is a list of [browserslist](https://browsersl.ist) queries that
  decides which CSS syntax is lowered and which vendor prefixes are added. It
  defaults to `{ "> .5% and last 5 versions" }`. JavaScript is minified but
  not transpiled.
- `source_maps = true` writes a `.map` file next to every stylesheet and
  script, with the sources embedded, and links it from the asset. It is off by
  default.

`config.highlight` picks the colours for highlighted code:

```lua
config = {
    highlight = { theme = "github_light", dark_theme = "github_dark" },
}
```

Code in Typst pages that names a language is highlighted with
[Lumis](https://github.com/leandrocp/lumis), in blocks and inline
(```` ```rust let answer = 42;``` ````). `theme` is the name of a Lumis theme
and generates a `highlight.css` asset, linked with
`get_asset('highlight.css')`. `dark_theme` is optional and applies inside
an element with `data-theme="dark"`, such as `<html>`. Without `highlight` the code is still
marked up, but no stylesheet is generated.

Only what `outputs` lists is written:

- `statisk.copy(glob)` copies files, relative to the site root. A file lands
  relative to the literal start of the glob, so `public/robots.txt` becomes
  `/robots.txt`. `:out("dir")` puts the files under `dir` instead.
- `statisk.template(glob)` builds templates, relative to `templates/`.
  `:out("path")` overrides where a single template is written.
- `:watch(glob)` re-renders a template when matching files change.
- `:filter(function(page) ... end)` selects which pages the template sees in
  `pages`.
- `:each(function(pages) ... end)` renders a template once per output the
  function returns, for tag pages and pagination.

`:each` gets the pages the template sees, sorted by output path, and returns a
list of outputs:

```lua
statisk.template("tag.html"):each(function(pages)
    local by_tag = {}
    for _, page in ipairs(pages) do
        for _, tag in ipairs(page.extra.tags or {}) do
            by_tag[tag] = by_tag[tag] or {}
            table.insert(by_tag[tag], page)
        end
    end

    local outputs = {}
    for tag, tagged in pairs(by_tag) do
        table.insert(outputs, {
            out = "tags/" .. statisk.slug(tag) .. "/index.html",
            title = "Tagged " .. tag,
            pages = tagged,
            context = { tag = tag },
        })
    end
    return outputs
end)
```

`out` is required. `title` replaces the template's title, `pages` is what the
template sees as `pages`, in the order given, and the values in `context` are
added to the template's variables without replacing the built-in ones. The
template itself is not written, and the generated pages are part of `pages`
for other templates, but not for other `:each` functions.

`statisk.slug("Static Sites")` returns `static-sites`. It keeps letters and
digits, so `C++` and `C` both become `c`; two outputs with the same path are an
error.

`data` is a table of your own that templates read as `data`:

```lua
return {
    data = {
        links = { "https://github.com/sondr3" },
        projects = require("data.projects"),
    },
}
```

`require` finds Lua files relative to the site root, so `data.projects` is
`data/projects.lua`, which returns a table. `statisk.json("data/cv.json")`
reads a JSON file, relative to the site root, as a table; `null` becomes
`nil`. In `statisk dev`, a change to a required file or a file read with
`statisk.json` reloads the configuration, even when the file is ignored.
`data` can hold strings, numbers, booleans and tables, but not functions.

## Pages

A template in `templates/` starts with TOML frontmatter:

```html
+++
title = "Home"
description = "Welcome"
+++

{% extends "_base.html" %}
```

The fields are `title` (required), `subtitle`, `description`, `slug`, `layout`,
`last_modified`, `created`, `draft` and `extra`. Any other field is an error.
XML templates may leave the frontmatter out.

A page with `draft = true` is built by `statisk dev` and left out of production
builds. `extra` is a table for your own data:

```toml
[extra]
repo = "https://github.com/sondr3/statisk"
language = "Rust"
```

In Typst that is `extra: (repo: "...", language: "Rust")`. Templates read it as
`extra.language`, or `page.extra.language` for an entry in `pages`, and filters
in `statisk.lua` see `page.extra` and `page.draft` too.

A Typst file in `content/` declares the same fields as metadata:

```typ
#metadata((title: "About", description: "About me")) <frontmatter>

== Hello, world!
```

`content/pages/about.typ` is written to `/about/` (or `/<slug>/`) and rendered
through the layout `templates/pages/[page].html`. Setting `layout = "post"`
uses `templates/[post].html` instead. Two pages that would be written to the
same path are an error.

`created` and `last_modified` take a date string or a Typst `datetime`:
`created: "2026-01-05"` or `created: datetime(year: 2026, month: 1, day: 5)`.
A `datetime` in `extra` reaches templates as a string like `2026-01-05`.

A Typst page can use any file in `content/`, by a path relative to itself or
from the content directory with a leading `/`:

```typ
#import "/_shared/layout.typ": note
#import "@preview/example:0.1.0": add

#image("photo.png")
#json("facts.json").answer
```

A page can also read the configuration through `sys.inputs`, which holds
`config`, `data` and `is_dev` with the same values as in templates:

```typ
#let site = sys.inputs.config.site
#link(site.url)[#site.title] has #sys.inputs.data.projects.len() projects.
```

Every `.typ` file is a page unless its name or one of its directories starts
with `_`. Images are embedded in the page. Packages are loaded from the same
places as the Typst CLI and downloaded from Typst Universe on first use.
Changing a file in `content/` that is not a page rebuilds every Typst page.

Templates whose name starts with `_` are partials for `extends` and `include`.

## Templates

Templates are [MiniJinja](https://docs.rs/minijinja). Values are escaped in
HTML and XML templates; use `|safe` for trusted HTML.

| Name | Value |
| --- | --- |
| `title`, `subtitle`, `description`, `slug`, `last_modified`, `created`, `draft`, `extra` | the page's frontmatter |
| `content` | the rendered Typst document, in a layout |
| `canonical_url` | the page's absolute URL |
| `pages` | every page: its frontmatter plus `url`, `canonical_url`, `out_path`, `dir`, `kind` and `content` |
| `config` | `site`, `author` and `config` from `statisk.lua` |
| `data` | `data` from `statisk.lua` |
| `is_dev` | true in `statisk dev` |
| `get_asset('styles.css')` | the built path of an asset, hashed in production |
| `value \| slug` | the same slug as `statisk.slug`, for linking to generated pages |

A page's `content` in `pages` is the rendered HTML of a Typst page, and empty
for templates. Unlike the layout's own `content` it is escaped, which is what a
feed's `<content type="html">` needs; use `{{ page.content | safe }}` in HTML.
A template that reads it should `:watch("content/**/*.typ")`, since editing a
page's text does not otherwise re-render the templates that list it.

# LICENSE

GPLv3+.
