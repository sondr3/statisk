#metadata((
  title: "Hello, world",
  description: "The first post",
  extra: (date: "2026-01-05", tags: ("Rust", "Static Sites")),
)) <frontmatter>

#import "/_shared/site.typ": byline
#import "_series.typ": series

Part of #series. #byline.

This site has #json("facts.json").pages pages.

#image("dot.svg")
