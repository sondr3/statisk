## v0.4.1
> 2026-12-20

## Summary

Fixes for the release pipeline.

### Commits
- [[`28d7166`](https://github.com/sondr3/statisk/commit/28d7166)] Find the assets directory from the build directory in build.rs
- [[`4e2f831`](https://github.com/sondr3/statisk/commit/4e2f831)] Only build macOS release binaries for aarch64
- [[`d2920f7`](https://github.com/sondr3/statisk/commit/d2920f7)] Fix commit links in older changelog entries

## v0.4.0
> 2026-12-20

## Summary

I ungave up on using Lua and moved back to using Typst for the type layer. This
is essentially a from the ground up rewrite of the whole thing.

### Commits
- [[`b2132e4`](https://github.com/sondr3/statisk/commit/b2132e4)] Read JSON files with statisk.json and reload when they change
- [[`41d79fd`](https://github.com/sondr3/statisk/commit/41d79fd)] Swap to my own formatting options
- [[`27754a7`](https://github.com/sondr3/statisk/commit/27754a7)] Highlight code with Lumis and generate the theme stylesheet
- [[`d3f666d`](https://github.com/sondr3/statisk/commit/d3f666d)] Add browser targets, source maps and check and clean commands
- [[`3dc238a`](https://github.com/sondr3/statisk/commit/3dc238a)] Let Typst pages set created and last_modified, and sort pages for :each
- [[`3969d69`](https://github.com/sondr3/statisk/commit/3969d69)] Test the example site with integration tests
- [[`270eff9`](https://github.com/sondr3/statisk/commit/270eff9)] Add :each for generated pages, statisk.slug and a slug filter
- [[`7ca933f`](https://github.com/sondr3/statisk/commit/7ca933f)] Let Typst pages use files, packages, today and sys.inputs
- [[`986b759`](https://github.com/sondr3/statisk/commit/986b759)] Add the rendered content of Typst pages to entries in pages
- [[`63e7c92`](https://github.com/sondr3/statisk/commit/63e7c92)] Expose data from statisk.lua to templates and watch required Lua files
- [[`f47f315`](https://github.com/sondr3/statisk/commit/f47f315)] Add extra and draft frontmatter fields and reject unknown ones
- [[`d3b29e0`](https://github.com/sondr3/statisk/commit/d3b29e0)] Handle the ergonomics items from the code review
- [[`7b76f68`](https://github.com/sondr3/statisk/commit/7b76f68)] Handle the performance items from the code review
- [[`46d1b56`](https://github.com/sondr3/statisk/commit/46d1b56)] Fix the likely bugs from the code review
- [[`265592a`](https://github.com/sondr3/statisk/commit/265592a)] Bump dependencies, move to minijinja 3 and drop minijinja-autoreload
- [[`374b09a`](https://github.com/sondr3/statisk/commit/374b09a)] Fix pedantic clippy lints and consolidate the tests
- [[`a358328`](https://github.com/sondr3/statisk/commit/a358328)] Use StatiskIgnore for source walking, watching and compression
- [[`3974475`](https://github.com/sondr3/statisk/commit/3974475)] Pin Rust 1.100.1, adopt mise/hk setup and generate CI with execuetion
- [[`341405e`](https://github.com/sondr3/statisk/commit/341405e)] Tidy Lua config loading and add tests for it
- [[`4049967`](https://github.com/sondr3/statisk/commit/4049967)] Re-render only the pages that read pages when summaries change
- [[`216013f`](https://github.com/sondr3/statisk/commit/216013f)] Seed watcher fingerprints at startup
- [[`1fc3659`](https://github.com/sondr3/statisk/commit/1fc3659)] Ignore watcher events for files that have not changed
- [[`da7968c`](https://github.com/sondr3/statisk/commit/da7968c)] Render everything when a partial rebuild changes page summaries
- [[`9f0d4d4`](https://github.com/sondr3/statisk/commit/9f0d4d4)] Add :filter() and pages to templates, run the dev loop in the main task
- [[`e0c8efd`](https://github.com/sondr3/statisk/commit/e0c8efd)] Track dirty outputs in the watcher and re-render only those
- [[`64d3b19`](https://github.com/sondr3/statisk/commit/64d3b19)] Build template pages from Lua outputs and honor :out()
- [[`4c20e26`](https://github.com/sondr3/statisk/commit/4c20e26)] Register statisk.template and resolve watch globs against root
- [[`da0b181`](https://github.com/sondr3/statisk/commit/da0b181)] Refactor output building to be relative to config roots
- [[`5471bad`](https://github.com/sondr3/statisk/commit/5471bad)] Add back StatiskIgnore to walk/ignore files
- [[`595aeca`](https://github.com/sondr3/statisk/commit/595aeca)] Start reimplementing Lua config setup
- [[`75e7a0d`](https://github.com/sondr3/statisk/commit/75e7a0d)] Make --verbose flag global
- [[`a0ae1fc`](https://github.com/sondr3/statisk/commit/a0ae1fc)] Why the fuck is 'cargo-check' running against nightly
- [[`4aae9ea`](https://github.com/sondr3/statisk/commit/4aae9ea)] Move back to a Lua based setup
- [[`cf39a18`](https://github.com/sondr3/statisk/commit/cf39a18)] Drop dashmap
- [[`08c032e`](https://github.com/sondr3/statisk/commit/08c032e)] Fix reload loop errors
- [[`9c1cdba`](https://github.com/sondr3/statisk/commit/9c1cdba)] Minor fixes for things
- [[`9bdf289`](https://github.com/sondr3/statisk/commit/9bdf289)] Change split_frontmatter to not explode
- [[`3c6ef52`](https://github.com/sondr3/statisk/commit/3c6ef52)] Fix Box::leak on every build_css invocation
- [[`d6e24ab`](https://github.com/sondr3/statisk/commit/d6e24ab)] Drop Context, Renderer, move to a cleaner build pipeline
- [[`f155fce`](https://github.com/sondr3/statisk/commit/f155fce)] Rewrite the watcher to be a single one filtering out things
- [[`9fc6ba0`](https://github.com/sondr3/statisk/commit/9fc6ba0)] Drop Kladd, we're wholesale into Typst now
- [[`bf7e2eb`](https://github.com/sondr3/statisk/commit/bf7e2eb)] Add back Typst support
- [[`07eb079`](https://github.com/sondr3/statisk/commit/07eb079)] Refactor out paths into StatiskConfig
- [[`a9ac7ef`](https://github.com/sondr3/statisk/commit/a9ac7ef)] Bump all dependencies
- [[`75ce4ea`](https://github.com/sondr3/statisk/commit/75ce4ea)] Add mise, hk for dev tools and git hooks
- [[`1d3391c`](https://github.com/sondr3/statisk/commit/1d3391c)] Swap to Axum and Tokio for serving things
- [[`a2374f2`](https://github.com/sondr3/statisk/commit/a2374f2)] Add Zstandard compression
- [[`fb3f523`](https://github.com/sondr3/statisk/commit/fb3f523)] Swap to KDL for configuration
- [[`0aedcf3`](https://github.com/sondr3/statisk/commit/0aedcf3)] Bump actions/checkout from 6 to 7 in the dependencies group
- [[`0e555cc`](https://github.com/sondr3/statisk/commit/0e555cc)] Bump softprops/action-gh-release from 2 to 3 in the dependencies group
- [[`4d90e21`](https://github.com/sondr3/statisk/commit/4d90e21)] Bump the dependencies group with 2 updates
- [[`b0fcb07`](https://github.com/sondr3/statisk/commit/b0fcb07)] Bump the dependencies group with 2 updates
- [[`aa2ff98`](https://github.com/sondr3/statisk/commit/aa2ff98)] Bump kladd to v0.2.0
- [[`6f8e579`](https://github.com/sondr3/statisk/commit/6f8e579)] Bump actions/checkout from 5 to 6 in the dependencies group

## v0.3.0
> 2025-11-12

## Summary

I gave up on using Lua to configure everything but instead started using my own markup language.

### Commits
- [[`a626144`](https://github.com/sondr3/statisk/commit/a626144)] Use trusted publishing
- [[`7be09c2`](https://github.com/sondr3/statisk/commit/7be09c2)] Bump kladd to handle my own website
- [[`6113494`](https://github.com/sondr3/statisk/commit/6113494)] Release v0.3.0
- [[`69ca3ff`](https://github.com/sondr3/statisk/commit/69ca3ff)] Only watch for kladd files
- [[`50f6567`](https://github.com/sondr3/statisk/commit/50f6567)] Drop jotdown and typst, use my own kladd
- [[`7bad147`](https://github.com/sondr3/statisk/commit/7bad147)] Bump the dependencies group with 2 updates
- [[`a50a1fe`](https://github.com/sondr3/statisk/commit/a50a1fe)] Apply some clippy lints
- [[`ed20fdb`](https://github.com/sondr3/statisk/commit/ed20fdb)] Figure out a stupid way to do imports with typst
- [[`d9cba0f`](https://github.com/sondr3/statisk/commit/d9cba0f)] Ignore HTML export warning from typst"
- [[`3dc86fa`](https://github.com/sondr3/statisk/commit/3dc86fa)] Ignore partial typst files when file watching
- [[`fa20bd4`](https://github.com/sondr3/statisk/commit/fa20bd4)] Bump typst to 0.14.0-rc for HTML goodness
- [[`4bdf530`](https://github.com/sondr3/statisk/commit/4bdf530)] Back to the TOML based configuration
- [[`16dfe32`](https://github.com/sondr3/statisk/commit/16dfe32)] Partial working thing, I guess?
- [[`df8bb50`](https://github.com/sondr3/statisk/commit/df8bb50)] Update compression to use StatiskIgnore
- [[`c3a6215`](https://github.com/sondr3/statisk/commit/c3a6215)] Handle building site in app context
- [[`a488625`](https://github.com/sondr3/statisk/commit/a488625)] Refactor globs for output events
- [[`8df3609`](https://github.com/sondr3/statisk/commit/8df3609)] Refactor entire output pipeline
- [[`6df2eba`](https://github.com/sondr3/statisk/commit/6df2eba)] Sketch out an approach for building output from Lua
- [[`a670024`](https://github.com/sondr3/statisk/commit/a670024)] Fix server and watcher thread spawning
- [[`fc9acf0`](https://github.com/sondr3/statisk/commit/fc9acf0)] Refactor out ignore crate to StatiskIgnore struct
- [[`0d73e5c`](https://github.com/sondr3/statisk/commit/0d73e5c)] Refactor file watching to use debouncer and watch the whole root dir
- [[`03b3931`](https://github.com/sondr3/statisk/commit/03b3931)] Add 'public_file' function, rename LuaOutput->Output
- [[`9d88536`](https://github.com/sondr3/statisk/commit/9d88536)] Move things into lua module
- [[`52794b6`](https://github.com/sondr3/statisk/commit/52794b6)] Refactor LuaOutput struct and builders again
- [[`5502b95`](https://github.com/sondr3/statisk/commit/5502b95)] Add walk/ignore to crawl for files
- [[`4b4327c`](https://github.com/sondr3/statisk/commit/4b4327c)] Move out dir to config
- [[`d3f8c6d`](https://github.com/sondr3/statisk/commit/d3f8c6d)] Add a config and root to lua config
- [[`d9008e5`](https://github.com/sondr3/statisk/commit/d9008e5)] Add globset
- [[`db82765`](https://github.com/sondr3/statisk/commit/db82765)] Rename config to meta
- [[`ed1eb1f`](https://github.com/sondr3/statisk/commit/ed1eb1f)] Add output builders for statisk config
- [[`aa4fb6c`](https://github.com/sondr3/statisk/commit/aa4fb6c)] After some reflection, I'll drop the asset Lua function
- [[`e7c55d5`](https://github.com/sondr3/statisk/commit/e7c55d5)] Add live reload script into Lua assets in dev mode
- [[`caf6d6a`](https://github.com/sondr3/statisk/commit/caf6d6a)] Add assets field and lua method to gather them
- [[`6d6a83b`](https://github.com/sondr3/statisk/commit/6d6a83b)] Switch to the LuaStatisk setup struct for configuring things
- [[`6033c2f`](https://github.com/sondr3/statisk/commit/6033c2f)] Add mode to the LuaStatisk struct
- [[`ea56ba0`](https://github.com/sondr3/statisk/commit/ea56ba0)] Add paths to lua config
- [[`c8452c9`](https://github.com/sondr3/statisk/commit/c8452c9)] Start moving to using Lua
- [[`0b95339`](https://github.com/sondr3/statisk/commit/0b95339)] Bump actions/checkout from 4 to 5 in the dependencies group
- [[`7ca96cb`](https://github.com/sondr3/statisk/commit/7ca96cb)] Bump actions/download-artifact from 4 to 5 in the dependencies group

## v0.2.6

> 2025-06-09

## Summary

Bug fix for XML minification.

### Commits

- [[`cd37709`](https://github.com/sondr3/statisk/commit/cd37709)] Don't minify XML, not actually supported
- [[`a6140d8`](https://github.com/sondr3/statisk/commit/a6140d8)] Make CI manually callable

## v0.2.5

> 2025-06-08

## Summary

Version bumps, removal of async for internal development server and fixes for HTML
minification.

### Commits

- [[`087cdab`](https://github.com/sondr3/statisk/commit/087cdab)] Compress all generated pages, whoops
- [[`74100d9`](https://github.com/sondr3/statisk/commit/74100d9)] Remove unnecessary HTML content from Typst documents
- [[`8cf48eb`](https://github.com/sondr3/statisk/commit/8cf48eb)] Bump dependencies
- [[`c2a6bfb`](https://github.com/sondr3/statisk/commit/c2a6bfb)] Clean up clippy lint
- [[`ea97d75`](https://github.com/sondr3/statisk/commit/ea97d75)] Add initial support for Typst
- [[`bd9375d`](https://github.com/sondr3/statisk/commit/bd9375d)] Bump dependencies, fix OXC code change
- [[`e7d0350`](https://github.com/sondr3/statisk/commit/e7d0350)] Bump to 1.85, edition='2024', fix lints/formatting
- [[`99bddd6`](https://github.com/sondr3/statisk/commit/99bddd6)] Small tweak of if statement
- [[`dc4d460`](https://github.com/sondr3/statisk/commit/dc4d460)] Add OXC and support for JS minification
- [[`8efdb7b`](https://github.com/sondr3/statisk/commit/8efdb7b)] Use simple-minify-html over SWC for HTML minification
- [[`541c185`](https://github.com/sondr3/statisk/commit/541c185)] Rename actions, check that building docs work
- [[`b6ae6e1`](https://github.com/sondr3/statisk/commit/b6ae6e1)] Remove axum and tokio, back to simple sync with astra

## v0.2.4

> 2025-02-15

## Summary

Fix 404 redirects not working with serve command, remove stray logging.

### Commits

- [[`fa1bfee`](https://github.com/sondr3/statisk/commit/fa1bfee)] Fix 404 pointing to the wrong file
- [[`857d1c4`](https://github.com/sondr3/statisk/commit/857d1c4)] Remove stray dbg!

## v0.2.3

> 2025-02-15

## Summary

Fix `statisk serve` deleting the `_dist` folder. Whoops.

### Commits

- [[`c8a6005`](https://github.com/sondr3/statisk/commit/c8a6005)] Minor tweaks to README
- [[`17d0a33`](https://github.com/sondr3/statisk/commit/17d0a33)] Also support macOS for GitHub Action
- [[`dbed0d4`](https://github.com/sondr3/statisk/commit/dbed0d4)] Only remove dist folder when building
- [[`e131494`](https://github.com/sondr3/statisk/commit/e131494)] Remove Windows from CI

## v0.2.2

> 2025-02-15

## Summary

HTML minification stopped working, this is now fixed.

### Commits

- [[`8e4bd70`](https://github.com/sondr3/statisk/commit/8e4bd70)] Fix SWC HTML minification

## v0.2.1

> 2025-02-14

## Summary

Bug fixes and version bumps. Now handles 404 and 500 pages explicitly, silences
WebSocket disconnect warnings and a major refactoring of the build pipeline.

### Commits

- [[`6072647`](https://github.com/sondr3/statisk/commit/6072647)] Handle 404/500 pages being included in sitemap
- [[`de48f40`](https://github.com/sondr3/statisk/commit/de48f40)] Fix some clippy lints
- [[`e9985f6`](https://github.com/sondr3/statisk/commit/e9985f6)] Handle 404 pages explicitly when building out_path
- [[`a16f762`](https://github.com/sondr3/statisk/commit/a16f762)] Silence WebSocket warnings for disconnected clients
- [[`34f2ad9`](https://github.com/sondr3/statisk/commit/34f2ad9)] Refactor whole context building and rendering pipeline
- [[`ecffc4b`](https://github.com/sondr3/statisk/commit/ecffc4b)] Bump jiff to 0.2
- [[`762c96d`](https://github.com/sondr3/statisk/commit/762c96d)] Use filename, not file stem in pages map
- [[`cfd6080`](https://github.com/sondr3/statisk/commit/cfd6080)] Move statisk binary to /usr/local/bin
- [[`446e3e3`](https://github.com/sondr3/statisk/commit/446e3e3)] Don't compile with lto=fat, IT IS SO SLOW
- [[`4dfa8b0`](https://github.com/sondr3/statisk/commit/4dfa8b0)] Correctly build page context too
- [[`7a13b75`](https://github.com/sondr3/statisk/commit/7a13b75)] Support XSL files in the template directory
- [[`c7d17e1`](https://github.com/sondr3/statisk/commit/c7d17e1)] Run action for example
- [[`ff54312`](https://github.com/sondr3/statisk/commit/ff54312)] Add GitHub Action

## 0.2.0

> 2025-02-09

## Summary

Initial release.

### Commits

- [[`de1b8c7`](https://github.com/sondr3/statisk/commit/de1b8c7)] Fix all clippy lints with a little pedantic stuff on
  top
- [[`c649507`](https://github.com/sondr3/statisk/commit/c649507)] Refactor templating and content to work for HTML and
  XML
- [[`c82b40c`](https://github.com/sondr3/statisk/commit/c82b40c)] Move template pages out from templates and into
  content
- [[`0c4fffa`](https://github.com/sondr3/statisk/commit/0c4fffa)] Add underscore to deserialize to silence warning
- [[`a0f30c7`](https://github.com/sondr3/statisk/commit/a0f30c7)] Move jotdown rendering to own file
- [[`88ab0bc`](https://github.com/sondr3/statisk/commit/88ab0bc)] Extract frontmatter into own file
- [[`e456214`](https://github.com/sondr3/statisk/commit/e456214)] Format stuff
- [[`5cbd4b4`](https://github.com/sondr3/statisk/commit/5cbd4b4)] Handle context and frontmatter in template pages
- [[`e502c9a`](https://github.com/sondr3/statisk/commit/e502c9a)] Refactor templating completely
- [[`451cb3a`](https://github.com/sondr3/statisk/commit/451cb3a)] Config cleanup
- [[`d246252`](https://github.com/sondr3/statisk/commit/d246252)] Clean out dir on launch to clean up files
- [[`a83f5b5`](https://github.com/sondr3/statisk/commit/a83f5b5)] Remove Metadata, pass Context around instead
- [[`fc298be`](https://github.com/sondr3/statisk/commit/fc298be)] Upgrade all dependencies
- [[`168eb1a`](https://github.com/sondr3/statisk/commit/168eb1a)] Rename Mode -> BuildMode, extract to own file
- [[`5d5fc9c`](https://github.com/sondr3/statisk/commit/5d5fc9c)] Bump minijinja, add get_asset function to env
- [[`6234412`](https://github.com/sondr3/statisk/commit/6234412)] Update snapshots for sitemap test
- [[`71392de`](https://github.com/sondr3/statisk/commit/71392de)] Fix some clippy lints
- [[`31758da`](https://github.com/sondr3/statisk/commit/31758da)] Remove Sass, use CSS and refactor whole CSS loading
  pipeline
- [[`7817132`](https://github.com/sondr3/statisk/commit/7817132)] Refactor watcher to report one file at a time
- [[`68b68b8`](https://github.com/sondr3/statisk/commit/68b68b8)] Fix XML urlset namespaces
- [[`848bbf0`](https://github.com/sondr3/statisk/commit/848bbf0)] Actually minify HTML using SWC
- [[`5a338b3`](https://github.com/sondr3/statisk/commit/5a338b3)] Fix serve also building site
- [[`dbae379`](https://github.com/sondr3/statisk/commit/dbae379)] Create date deserializers for content
- [[`c35d549`](https://github.com/sondr3/statisk/commit/c35d549)] Fix sitemap generation, again
- [[`bccd7cf`](https://github.com/sondr3/statisk/commit/bccd7cf)] Handle WebSocket with new axum and include
  livereload.js in app
- [[`1c6221f`](https://github.com/sondr3/statisk/commit/1c6221f)] Bump axum and tower-http, fix errors
- [[`037ab51`](https://github.com/sondr3/statisk/commit/037ab51)] Add CLI, handle paths better
- [[`b095091`](https://github.com/sondr3/statisk/commit/b095091)] Move things out of the site/ folder
- [[`9b6ab8d`](https://github.com/sondr3/statisk/commit/9b6ab8d)] Add a simple example site
- [[`bfd903a`](https://github.com/sondr3/statisk/commit/bfd903a)] Make last_modified optional in content
- [[`e668f51`](https://github.com/sondr3/statisk/commit/e668f51)] Add the most basic of basic configs
- [[`697cab5`](https://github.com/sondr3/statisk/commit/697cab5)] Fix some clippy lints
- [[`822e1db`](https://github.com/sondr3/statisk/commit/822e1db)] Move from minify-html to swc for HTML minification
- [[`d42fe1f`](https://github.com/sondr3/statisk/commit/d42fe1f)] Use jiff instead of time
- [[`f37f374`](https://github.com/sondr3/statisk/commit/f37f374)] Track sitemap snapshot test
- [[`49d7341`](https://github.com/sondr3/statisk/commit/49d7341)] Whoops, managed to merge both projects
- [[`e175e5c`](https://github.com/sondr3/statisk/commit/e175e5c)] Purge git-ignore, rename to statisk
- [[`88d3660`](https://github.com/sondr3/statisk/commit/88d3660)] Use xml-rs to build a sitemap
- [[`6a4465b`](https://github.com/sondr3/statisk/commit/6a4465b)] Copy over old static site generator
- [[`ff4150d`](https://github.com/sondr3/statisk/commit/ff4150d)] In the beginning there was darkness...
- [[`1de824b`](https://github.com/sondr3/statisk/commit/1de824b)] Merge pull request #1 from usure/patch-1
- [[`c278032`](https://github.com/sondr3/statisk/commit/c278032)] it now prints the help guide if ARGV is empty.
- [[`80cc591`](https://github.com/sondr3/statisk/commit/80cc591)] Start on CLI
- [[`667c826`](https://github.com/sondr3/statisk/commit/667c826)] Set version to 0.0.1
- [[`a96db99`](https://github.com/sondr3/statisk/commit/a96db99)] Initial commit


