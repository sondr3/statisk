use anyhow::{Result, anyhow, bail};
use lumis::{
    Budget, HighlightOptions,
    events::HighlightEvent,
    highlight::highlight_events_with_options,
    html::scope_to_class,
    languages::Language,
    themes::{self, CssBuilder, Theme},
};
use typst::{
    Library,
    foundations::{Content, NativeElement, Packed, ShowFn, Smart, Target},
    layout::BlockElem,
    syntax::Span,
    text::{LinebreakElem, RawElem, RawLine, TextElem},
};
use typst_html::{HtmlElem, attr, tag};

use crate::lua::HighlightConfig;

fn theme(name: &str) -> Result<Theme> {
    themes::get(name).map_err(|_| anyhow!("unknown highlight theme {name}"))
}

pub fn stylesheet(config: &HighlightConfig) -> Result<Option<String>> {
    let Some(light) = &config.theme else {
        if config.dark_theme.is_some() {
            bail!("highlight.dark_theme needs highlight.theme");
        }
        return Ok(None);
    };

    let mut css = CssBuilder::new(&theme(light)?).build();
    if let Some(dark) = &config.dark_theme {
        let dark = CssBuilder::new(&theme(dark)?)
            .layout(false)
            .scope("[data-theme=dark]")
            .build();
        css.push('\n');
        css.push_str(&dark);
    }

    Ok(Some(css))
}

pub fn install(library: &mut Library) {
    library.styles.set(RawElem::theme, Smart::Custom(None));
    library.rules.replace(Target::Html, RAW_RULE);
}

const RAW_RULE: ShowFn<RawElem> = |elem, _, styles| {
    let lines = elem.lines.as_deref().unwrap_or_default();
    let lang = elem.lang.get_ref(styles);
    let block = elem.block.get(styles);

    let highlighted = lang
        .as_deref()
        .map(|lang| Language::guess(Some(lang), ""))
        .filter(|language| *language != Language::PlainText)
        .and_then(|language| highlight(lines, language));

    let mut seq = Vec::with_capacity((2 * lines.len()).saturating_sub(1));
    for (i, line) in lines.iter().enumerate() {
        if i != 0 {
            seq.push(LinebreakElem::shared().clone());
        }

        seq.push(match &highlighted {
            Some(bodies) => Packed::new(RawLine::new(
                line.number,
                line.count,
                line.text.clone(),
                bodies[i].clone(),
            ))
            .spanned(line.span())
            .pack(),
            None => line.clone().pack(),
        });
    }

    let class = highlighted.is_some().then_some("lumis");
    let code = HtmlElem::new(tag::code)
        .with_optional_attr(attr::class, class.filter(|_| !block))
        .with_optional_attr(typst_html::HtmlAttr::constant("data-lang"), lang.clone())
        .with_body(Some(Content::sequence(seq)))
        .pack()
        .spanned(elem.span());

    Ok(if block {
        BlockElem::packed(
            HtmlElem::new(tag::pre)
                .with_optional_attr(attr::class, class)
                .with_body(Some(code))
                .pack()
                .spanned(elem.span()),
        )
    } else {
        code
    })
};

struct Scope {
    class: Option<String>,
    children: Vec<Content>,
}

fn highlight(lines: &[Packed<RawLine>], language: Language) -> Option<Vec<Content>> {
    let source = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    let options = HighlightOptions::<()>::new().budget(Budget::new().time_limit(None));
    let events = highlight_events_with_options(&source, language, options)
        .inspect_err(|err| tracing::warn!("could not highlight {language:?} code: {err}"))
        .ok()?;

    let mut done = Vec::with_capacity(lines.len());
    let mut open = vec![Scope {
        class: None,
        children: Vec::new(),
    }];

    let span_at = |line: usize| lines.get(line).map_or_else(Span::detached, Packed::span);

    for event in &events {
        match event {
            HighlightEvent::Start { .. } => open.push(Scope {
                class: Some(scope_to_class(event.scope().unwrap_or_default())),
                children: Vec::new(),
            }),
            HighlightEvent::End => close(&mut open, span_at(done.len())),
            HighlightEvent::Source { start, end } => {
                for (i, piece) in source.get(*start..*end)?.split('\n').enumerate() {
                    if i != 0 {
                        done.push(break_line(&mut open, span_at(done.len())));
                    }
                    if !piece.is_empty() {
                        let text = TextElem::packed(piece).spanned(span_at(done.len()));
                        open.last_mut()?.children.push(text);
                    }
                }
            }
            _ => {}
        }
    }

    done.push(break_line(&mut open, span_at(done.len())));

    (done.len() == lines.len()).then_some(done)
}

fn close(open: &mut Vec<Scope>, span: Span) {
    if open.len() < 2 {
        return;
    }
    let Some(scope) = open.pop() else { return };
    let Some(parent) = open.last_mut() else {
        return;
    };
    if scope.children.is_empty() {
        return;
    }

    let body = Content::sequence(scope.children);
    parent.children.push(match scope.class {
        Some(class) => HtmlElem::new(tag::span)
            .with_attr(attr::class, class)
            .with_body(Some(body))
            .pack()
            .spanned(span),
        None => body,
    });
}

fn break_line(open: &mut Vec<Scope>, span: Span) -> Content {
    let classes: Vec<_> = open
        .iter()
        .skip(1)
        .map(|scope| scope.class.clone())
        .collect();
    while open.len() > 1 {
        close(open, span);
    }

    let line = Content::sequence(std::mem::take(&mut open[0].children));
    open.extend(classes.into_iter().map(|class| Scope {
        class,
        children: Vec::new(),
    }));
    line
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::typst::{TypstInputs, compile_typst};

    fn html(body: &str) -> String {
        let source = format!("#metadata((title: \"A\")) <frontmatter>\n\n{body}");
        let root = Path::new("/site/content");
        compile_typst(
            &source,
            &root.join("pages/a.typ"),
            root,
            &TypstInputs::default(),
        )
        .unwrap()
        .html
    }

    #[test]
    fn blocks_are_highlighted_line_by_line() {
        assert_eq!(
            html("```rust\n/* one\n\n   two */\nlet a = \"<b>\";\n```"),
            concat!(
                "<pre class=\"lumis\"><code data-lang=\"rust\">",
                "<span class=\"l-comment\">/* one</span>\n\n",
                "<span class=\"l-comment\">   two */</span>\n",
                "<span class=\"l-keyword\">let</span> <span class=\"l-variable\">a</span> ",
                "<span class=\"l-operator\">=</span> <span class=\"l-string\">\"&lt;b>\"</span>",
                "<span class=\"l-punctuation-delimiter\">;</span></code></pre>",
            )
        );
    }

    #[test]
    fn inline_code_is_highlighted_when_it_names_a_language() {
        assert_eq!(
            html("A `plain` and ```rust u32``` one."),
            concat!(
                "<p>A <code>plain</code> and <code class=\"lumis\" data-lang=\"rust\">",
                "<span class=\"l-type-builtin\">u32</span></code> one.</p>",
            )
        );
    }

    #[test]
    fn unknown_and_missing_languages_stay_plain() {
        assert_eq!(
            html("```nope\na < b\n```"),
            "<pre><code data-lang=\"nope\">a &lt; b</code></pre>"
        );
        assert_eq!(html("```\nplain\n```"), "<pre><code>plain</code></pre>");
    }

    #[test]
    fn show_rules_on_raw_lines_wrap_highlighted_lines() {
        let rule = "#show raw.line: it => html.elem(\"span\", attrs: (data-line: str(it.number)), it.body)";
        assert_eq!(
            html(&format!("{rule}\n```rust\n1\n2\n```")),
            concat!(
                "<pre class=\"lumis\"><code data-lang=\"rust\">",
                "<span data-line=\"1\"><span class=\"l-number\">1</span></span>\n",
                "<span data-line=\"2\"><span class=\"l-number\">2</span></span></code></pre>",
            )
        );
    }
}
