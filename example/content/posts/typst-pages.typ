#metadata((
  title: "Typst pages",
  description: "Writing pages in Typst",
  created: datetime(year: 2026, month: 2, day: 10),
  last_modified: datetime(year: 2026, month: 2, day: 12),
  extra: (tags: ("Rust",)),
)) <frontmatter>

#let inputs = sys.inputs

#inputs.config.site.title has #inputs.data.links.len() links by
#inputs.data.author and this is a #if inputs.is_dev [dev] else [production]
build.

Code is highlighted when it names a language, in blocks and inline, like
```rust let answer = 42;```:

```rust
fn main() {
    println!("Hello, world!");
}
```
