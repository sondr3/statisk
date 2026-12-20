use std::path::Path;

use anyhow::{Context, Result};
use lightningcss::{
    printer::PrinterOptions,
    stylesheet::{MinifyOptions, StyleSheet},
    targets::{Browsers, Targets},
};
use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_mangler::MangleOptions;
use oxc_minifier::{CompressOptions, Minifier, MinifierOptions};
use oxc_parser::Parser;
use oxc_span::SourceType;
use parcel_sourcemap::SourceMap;
use simple_minify_html::minify_str;

pub fn html(content: &str) -> Vec<u8> {
    minify_str(content, None)
}

pub struct Minified {
    pub code: String,
    pub source_map: Option<String>,
}

pub fn js(content: &str, kind: Option<SourceType>, source_map: Option<&Path>) -> Result<Minified> {
    let allocator = Allocator::default();
    let source_type = kind.unwrap_or(SourceType::cjs());
    let ret = Parser::new(&allocator, content, source_type).parse();
    if ret.fatal_error || ret.diagnostics.has_errors() {
        let errors: Vec<String> = ret.diagnostics.errors().map(ToString::to_string).collect();
        anyhow::bail!("{}", errors.join("; "));
    }
    let mut program = ret.program;
    let options = MinifierOptions {
        mangle: Some(MangleOptions::default()),
        compress: Some(CompressOptions::default()),
        mangle_properties: None,
    };
    let ret = Minifier::new(options).minify(&allocator, &mut program);
    let options = CodegenOptions {
        source_map_path: source_map.map(Path::to_path_buf),
        ..CodegenOptions::minify()
    };
    let ret = Codegen::new()
        .with_options(options)
        .with_scoping(ret.scoping)
        .build(&program);
    Ok(Minified {
        source_map: ret.map.map(|map| map.to_json_string()),
        code: ret.code,
    })
}

pub fn targets(browsers: &[String]) -> Result<Targets> {
    let browsers = Browsers::from_browserslist(browsers)
        .with_context(|| format!("invalid browsers {browsers:?}"))?;
    Ok(Targets {
        browsers,
        ..Default::default()
    })
}

pub fn css(
    stylesheet: &mut StyleSheet,
    browsers: &[String],
    source_map: Option<&mut SourceMap>,
) -> Result<String> {
    let targets = targets(browsers)?;

    let minify_opts = MinifyOptions {
        targets,
        ..Default::default()
    };

    stylesheet.minify(minify_opts)?;

    let printer_opts = PrinterOptions {
        minify: true,
        targets,
        source_map,
        ..Default::default()
    };

    let res = stylesheet.to_css(printer_opts)?;
    Ok(res.code)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use lightningcss::stylesheet::{ParserOptions, StyleSheet};

    fn css(source: &str, browsers: &[&str]) -> String {
        let browsers: Vec<String> = browsers.iter().map(ToString::to_string).collect();
        let mut stylesheet = StyleSheet::parse(source, ParserOptions::default()).unwrap();
        super::css(&mut stylesheet, &browsers, None).unwrap()
    }

    #[test]
    fn browsers_decide_which_css_is_lowered() {
        let source = "a { &:hover { color: red } }";
        assert_eq!(css(source, &["chrome 130"]), "a{&:hover{color:red}}");
        assert_eq!(css(source, &["chrome 80"]), "a:hover{color:red}");
    }

    #[test]
    fn invalid_browsers_are_an_error() {
        let error = super::targets(&["not a browser 3".to_string()]).unwrap_err();
        assert!(
            format!("{error:#}").contains("invalid browsers"),
            "{error:#}"
        );
    }

    #[test]
    fn js_source_maps_name_the_source() {
        let source = "const answer = 42;\nconsole.log(answer);\n";
        let minified = super::js(source, None, Some(Path::new("js/app.js"))).unwrap();
        let map: serde_json::Value = serde_json::from_str(&minified.source_map.unwrap()).unwrap();
        assert_eq!(map["sources"], serde_json::json!(["js/app.js"]));
        assert_eq!(map["sourcesContent"], serde_json::json!([source]));

        assert!(super::js(source, None, None).unwrap().source_map.is_none());
    }

    #[test]
    fn test_minify_html() {
        let html = r#"
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <title>Test</title>
  </head>
  <body>
    <h1>Hello</h1>
    <p class="test">World</p>
  </body>
</html>        
        "#
        .trim();
        let minified = String::from_utf8(super::html(html)).unwrap();
        insta::assert_snapshot!(minified);
    }
}
