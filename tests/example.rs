use std::{
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::TempDir;
use walkdir::WalkDir;

const COMPRESSED: [&str; 3] = ["br", "gz", "zst"];

struct Built {
    _dir: TempDir,
    out: PathBuf,
}

fn example_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("example")
}

fn files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.path().strip_prefix(root).unwrap().to_owned())
        .collect();
    files.sort();
    files
}

fn build() -> Built {
    let dir = tempfile::tempdir().unwrap();
    let example = example_dir();
    for file in files(&example) {
        if file.starts_with("_dist") {
            continue;
        }
        let target = dir.path().join(&file);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(example.join(&file), target).unwrap();
    }

    let output = Command::new(env!("CARGO_BIN_EXE_statisk"))
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let out = dir.path().join("_dist");
    Built { _dir: dir, out }
}

fn is_compressed(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| COMPRESSED.iter().any(|c| ext == *c))
}

fn is_hash(part: &str) -> bool {
    part.len() == 8 && part.chars().all(|c| c.is_ascii_hexdigit())
}

fn without_hash(path: &Path) -> String {
    let path = path.to_string_lossy();
    let parts: Vec<&str> = path
        .split('.')
        .map(|part| if is_hash(part) { "[hash]" } else { part })
        .collect();
    parts.join(".")
}

impl Built {
    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.out.join(path)).unwrap()
    }

    fn written(&self) -> Vec<String> {
        files(&self.out)
            .iter()
            .filter(|file| !is_compressed(file))
            .map(|file| without_hash(file))
            .collect()
    }

    fn compressed(&self, path: &str) -> Vec<String> {
        COMPRESSED
            .iter()
            .filter(|ext| self.out.join(format!("{path}.{ext}")).exists())
            .map(ToString::to_string)
            .collect()
    }
}

fn assert_in_order(haystack: &str, needles: &[&str]) {
    let mut rest = haystack;
    for needle in needles {
        let Some(index) = rest.find(needle) else {
            panic!("expected {needle:?} in order {needles:?} in:\n{haystack}");
        };
        rest = &rest[index + needle.len()..];
    }
}

fn assert_lacks(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "unexpected {needle:?} in:\n{haystack}"
    );
}

#[test]
fn only_what_outputs_list_is_written() {
    insta::assert_snapshot!(build().written().join("\n"));
}

#[test]
fn sitemap_lists_every_page() {
    insta::assert_snapshot!(build().read("sitemap.xml"));
}

#[test]
fn feed_lists_every_post() {
    insta::assert_snapshot!(build().read("feeds/posts.xml"));
}

#[test]
fn copied_files_are_not_changed() {
    let site = build();
    for (source, copied) in [
        ("public/robots.txt", "robots.txt"),
        (
            "public/.well-known/security.txt",
            ".well-known/security.txt",
        ),
        ("LICENSE.txt", "meta/LICENSE.txt"),
    ] {
        let source = std::fs::read_to_string(example_dir().join(source)).unwrap();
        assert_eq!(site.read(copied), source, "{copied}");
    }
}

#[test]
fn text_output_is_minified_and_compressed() {
    let site = build();
    let index = site.read("index.html");
    assert_eq!(index.lines().count(), 1, "{index}");
    assert_eq!(site.compressed("index.html"), COMPRESSED);
    assert_eq!(site.compressed("sitemap.xml"), COMPRESSED);

    let styles: Vec<PathBuf> = files(&site.out)
        .into_iter()
        .filter(|file| without_hash(file) == "styles.[hash].css")
        .collect();
    assert_eq!(styles.len(), 1);
    assert_eq!(site.compressed(&styles[0].to_string_lossy()), COMPRESSED);
}

#[test]
fn pages_link_to_the_hashed_assets() {
    let site = build();
    let index = site.read("index.html");
    let stylesheets: Vec<PathBuf> = files(&site.out)
        .into_iter()
        .filter(|file| file.extension().is_some_and(|ext| ext == "css"))
        .collect();
    assert_eq!(stylesheets.len(), 2);
    for stylesheet in stylesheets {
        assert_in_order(&index, &[&format!("href=/{}", stylesheet.display())]);
    }
}

#[test]
fn each_renders_a_template_once_per_output() {
    let site = build();

    let rust = site.read("tags/rust/index.html");
    assert_in_order(
        &rust,
        &[
            "<title>Tagged Rust",
            "https://www.example.org/tags/rust/",
            "id=rust",
            "Tagged Rust",
            "Typst pages",
            "Hello, world",
        ],
    );
    assert_lacks(&rust, "Untagged");

    let static_sites = site.read("tags/static-sites/index.html");
    assert_in_order(
        &static_sites,
        &["id=static-sites", "Tagged Static Sites", "Hello, world"],
    );
    assert_lacks(&static_sites, "Typst pages");

    let first = site.read("blog/index.html");
    assert_in_order(
        &first,
        &["Blog, page 1 of 2", "Untagged", "Typst pages", "/blog/2/"],
    );
    assert_lacks(&first, "Hello, world");

    let second = site.read("blog/2/index.html");
    assert_in_order(&second, &["Blog, page 2 of 2", "Hello, world", "/blog/"]);
    assert_lacks(&second, "Untagged");

    assert_in_order(
        &site.read("hello-world/index.html"),
        &["/tags/rust/", "Rust", "/tags/static-sites/", "Static Sites"],
    );
}

#[test]
fn generated_pages_are_pages_for_other_templates() {
    let sitemap = build().read("sitemap.xml");
    for path in ["blog/", "blog/2/", "tags/rust/", "tags/static-sites/"] {
        let path = path.replace('/', "&#x2f;");
        assert_in_order(&sitemap, &[&format!("www.example.org&#x2f;{path}</loc>")]);
    }
}

#[test]
fn filter_selects_the_pages_a_template_sees() {
    let site = build();

    let sitemap = site.read("sitemap.xml");
    assert_eq!(sitemap.matches("<url>").count(), 13, "{sitemap}");
    assert_lacks(&sitemap, "404");
    assert_lacks(&sitemap, "xml</loc>");

    let projects = site.read("projects/index.html");
    assert_in_order(&projects, &["/statisk/", "statisk"]);
    assert_lacks(&projects, "notes");
}

#[test]
fn drafts_and_ignored_sources_are_left_out() {
    let site = build();
    let everything: String = site
        .written()
        .iter()
        .filter(|file| file.ends_with(".html") || file.ends_with(".xml"))
        .map(|file| site.read(file))
        .collect();
    for missing in ["Unfinished", "Drafts", "Ignored", "Unlisted"] {
        assert_lacks(&everything, missing);
    }
}

#[test]
fn extra_reaches_templates_and_filters() {
    let site = build();
    assert_in_order(
        &site.read("projects/index.html"),
        &["Since 2024-01-02", "statisk", "(Rust)"],
    );
    assert_in_order(&site.read("statisk/index.html"), &["Written in Rust"]);
    assert_in_order(&site.read("notes/index.html"), &["Written in Lua"]);
}

#[test]
fn dates_reach_templates() {
    let site = build();
    assert_in_order(
        &site.read("typst-pages/index.html"),
        &["datetime=2026-02-10", "2026-02-10"],
    );
    assert_in_order(
        &site.read("hello-world/index.html"),
        &["datetime=2026-01-05", "2026-01-05"],
    );

    let sitemap = site.read("sitemap.xml");
    assert_in_order(
        &sitemap,
        &[
            "projects&#x2f;</loc>",
            "<lastmod>2026-04-01</lastmod>",
            "typst-pages&#x2f;</loc>",
            "<lastmod>2026-02-12</lastmod>",
        ],
    );
    assert_eq!(sitemap.matches("<lastmod>").count(), 2);
}

#[test]
fn data_reaches_templates() {
    let index = build().read("index.html");
    assert_in_order(
        &index,
        &[
            "By Test User",
            "https://github.com/sondr3/statisk",
            "GitHub",
            "https://crates.io/crates/statisk",
            "crates.io",
        ],
    );
}

#[test]
fn out_overrides_the_output_path() {
    let feed = build().read("feeds/posts.xml");
    assert_in_order(
        &feed,
        &["www.example.org&#x2f;feeds&#x2f;posts.xml\" rel=\"self\""],
    );
}

#[test]
fn pages_carry_the_escaped_content_of_typst_pages() {
    let feed = build().read("feeds/posts.xml");
    assert_eq!(feed.matches("<entry>").count(), 3, "{feed}");
    assert_in_order(
        &feed,
        &[
            "<title>Hello, world</title>",
            "&lt;p&gt;Part of Building statisk.",
            "<title>Untagged</title>",
            "<content type=\"html\">&lt;p&gt;Nothing to see here.&lt;&#x2f;p&gt;</content>",
        ],
    );
}

#[test]
fn typst_pages_load_files_from_the_content_directory() {
    let post = build().read("hello-world/index.html");
    assert_in_order(
        &post,
        &[
            "Part of Building statisk.",
            "Written for Example site.",
            "This site has 42 pages.",
            "data:image/svg+xml",
        ],
    );
}

#[test]
fn typst_pages_read_the_configuration_from_sys_inputs() {
    let post = build().read("typst-pages/index.html");
    assert_in_order(
        &post,
        &["Example site has 2 links by Test User and this is a production build."],
    );
}
