#metadata((
  title: "Typst pages",
  description: "Writing pages in Typst",
  extra: (date: "2026-02-10", tags: ("Rust",)),
)) <frontmatter>

#let inputs = sys.inputs

#inputs.config.site.title has #inputs.data.links.len() links by
#inputs.data.author and this is a #if inputs.is_dev [dev] else [production]
build.
