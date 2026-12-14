//! # render — Pure-Rust Rich Terminal Renderer (inspired by `NahumLitvin/prismantis` & `OpenSource03/harnss`)
//!
//! Renders:
//! - Pixel-art **Musaid robot-bubble mascot** in crisp Unicode half-blocks (`▀▄█`)
//! - Styled Markdown headings, bold/code inline spans, bullet lists, blockquotes
//! - Aligned Unicode box-drawing GFM tables (`┌─┬─┐`, `├─┼─┤`, `└─┴─┘`)
//! - Syntax-highlighted fenced code blocks (`╭─ rust ───`)
//! - Colored inline diff cards (`- red` / `+ green` / `@@ cyan`)
//! - Terminal Unicode Mermaid diagram renderer (`flowchart`/`graph`, `sequenceDiagram`, bar charts)
use crate::theme::ThemePalette;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Render the iconic Musaid pixel-art robot-bubble mascot in crisp dual-color terminal
/// half-blocks (`▀` with fg=top pixel, bg=bottom pixel) so the coral-pink visor, white round
/// eyes, ear-pods, antenna bulb, smile, and chat-bubble tail render cleanly with zero black gaps.
pub fn musaid_mascot_lines(theme: &ThemePalette) -> Vec<Line<'static>> {
    // 19x16 pixel bitmap traced from official Musaid logo-mark.png ('.'=bg, 'W'=fg, 'P'=accent).
    const GRID: [&str; 16] = [
        "........WWW........",
        "........WWW........",
        ".........W.........",
        "......WWWWWWW......",
        "....WWWWWWWWWWW....",
        "...WWWWWWWWWWWWW...",
        ".W.WWPPPPPPPPPWW.W.",
        ".W.WWPWWPPPWWPWW.W.",
        ".W.WWPWWPPPWWPWW.W.",
        ".W.WWPPPPPPPPPWW.W.",
        "...WWWWWWWWWWWWW...",
        "....WWWPPPPPWWW....",
        ".....WWWPPPWWW.....",
        "......WWWWWWW......",
        ".......WWWW........",
        ".......WW..........",
    ];

    let pixel_color = |ch: u8| match ch {
        b'W' => theme.fg.color(),
        b'P' => theme.accent.color(),
        _ => theme.bg.color(),
    };

    let mut out = Vec::with_capacity(11);
    for pair in GRID.chunks_exact(2) {
        let top = pair[0].as_bytes();
        let bot = pair[1].as_bytes();
        let mut spans = vec![Span::styled("  ", Style::default().bg(theme.bg.color()))];
        for i in 0..top.len() {
            let tc = pixel_color(top[i]);
            let bc = pixel_color(bot[i]);
            if top[i] == b'.' && bot[i] == b'.' {
                spans.push(Span::styled(" ", Style::default().bg(theme.bg.color())));
            } else if tc == bc {
                spans.push(Span::styled("█", Style::default().fg(tc).bg(bc)));
            } else {
                spans.push(Span::styled("▀", Style::default().fg(tc).bg(bc)));
            }
        }
        out.push(Line::from(spans));
    }

    out.push(Line::from(Span::styled(
        "        Musaid",
        Style::default().fg(theme.fg.color()).add_modifier(Modifier::BOLD),
    )));
    out.push(Line::from(Span::styled(
        "   Your AI Co-worker",
        Style::default().fg(theme.accent.color()),
    )));
    out.push(Line::from(Span::styled(
        "  ───────────────────",
        Style::default().fg(theme.muted.color()),
    )));
    out
}

/// Render a colored inline diff card (`code.edit` or ` ```diff ` block).
pub fn render_diff_card(title: &str, diff: &str, theme: &ThemePalette) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let border = Style::default().fg(theme.border.color());
    out.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("╭─ ", border),
        Span::styled(
            format!("diff: {title}"),
            Style::default().fg(theme.accent.color()).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ────────────────────", border),
    ]));
    for raw in diff.lines().take(36) {
        let style = if raw.starts_with('+') && !raw.starts_with("+++") {
            Style::default().fg(theme.diff_add.color())
        } else if raw.starts_with('-') && !raw.starts_with("---") {
            Style::default().fg(theme.diff_del.color())
        } else if raw.starts_with("@@") {
            Style::default().fg(theme.secondary.color()).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted.color())
        };
        out.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("│ ", border),
            Span::styled(raw.to_string(), style),
        ]));
    }
    out.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("╰──────────────────────────────────────", border),
    ]));
    out
}

/// Render full Markdown text into rich styled `ratatui::Line`s (tables, syntax-highlighted code,
/// inline diffs, and Unicode Mermaid diagrams).
pub fn render_markdown(text: &str, theme: &ThemePalette, max_width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // 1. Fenced code block (```lang ... ```)
        if let Some(lang_raw) = trimmed.strip_prefix("```") {
            let lang = lang_raw.trim().to_lowercase();
            i += 1;
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                body.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let block = body.join("\n");
            if lang == "diff" {
                out.extend(render_diff_card("patch", &block, theme));
            } else if lang == "mermaid" {
                out.extend(render_mermaid(&block, theme));
            } else {
                out.extend(render_code_block(&lang, &body, theme));
            }
            continue;
        }

        // 2. GFM Markdown table (| a | b | followed by |---|---|)
        if trimmed.starts_with('|')
            && trimmed.ends_with('|')
            && i + 1 < lines.len()
            && is_table_separator(lines[i + 1].trim())
        {
            let mut table_rows = vec![parse_table_row(trimmed)];
            i += 2; // skip header & separator
            while i < lines.len() {
                let r = lines[i].trim();
                if r.starts_with('|') && r.ends_with('|') {
                    table_rows.push(parse_table_row(r));
                    i += 1;
                } else {
                    break;
                }
            }
            out.extend(render_table(&table_rows, theme, max_width.saturating_sub(4)));
            continue;
        }

        // 3. Headings
        if let Some(h) = trimmed.strip_prefix("### ") {
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(h.to_string(), Style::default().fg(theme.secondary.color()).add_modifier(Modifier::BOLD)),
            ]));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(h.to_string(), Style::default().fg(theme.accent.color()).add_modifier(Modifier::BOLD)),
            ]));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    h.to_string(),
                    Style::default()
                        .fg(theme.accent.color())
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                ),
            ]));
        } else if let Some(bq) = trimmed.strip_prefix("> ") {
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled("▎ ", Style::default().fg(theme.accent.color())),
                Span::styled(bq.to_string(), Style::default().fg(theme.muted.color()).add_modifier(Modifier::ITALIC)),
            ]));
        } else if trimmed == "---" || trimmed == "***" {
            out.push(Line::from(Span::styled(
                "  ────────────────────────────────────────",
                Style::default().fg(theme.border.color()),
            )));
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            let mut spans = vec![
                Span::raw("  "),
                Span::styled("• ", Style::default().fg(theme.accent.color())),
            ];
            spans.extend(parse_inline(&trimmed[2..], theme));
            out.push(Line::from(spans));
        } else {
            let mut spans = vec![Span::raw("  ")];
            spans.extend(parse_inline(line, theme));
            out.push(Line::from(spans));
        }
        i += 1;
    }
    out
}

/// Parse inline `**bold**` and `` `code` `` spans cleanly.
fn parse_inline(line: &str, theme: &ThemePalette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = line;
    let base = Style::default().fg(theme.fg.color());

    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");
        match (next_code, next_bold) {
            (Some(ci), bi) if bi.is_none_or(|b| ci < b) => {
                if ci > 0 {
                    spans.push(Span::styled(rest[..ci].to_string(), base));
                }
                let after = &rest[ci + 1..];
                if let Some(end) = after.find('`') {
                    spans.push(Span::styled(
                        after[..end].to_string(),
                        Style::default().fg(theme.accent.color()).bg(theme.surface.color()),
                    ));
                    rest = &after[end + 1..];
                } else {
                    spans.push(Span::styled(rest[ci..].to_string(), base));
                    break;
                }
            }
            (_, Some(bi)) => {
                if bi > 0 {
                    spans.push(Span::styled(rest[..bi].to_string(), base));
                }
                let after = &rest[bi + 2..];
                if let Some(end) = after.find("**") {
                    spans.push(Span::styled(
                        after[..end].to_string(),
                        Style::default().fg(theme.fg.color()).add_modifier(Modifier::BOLD),
                    ));
                    rest = &after[end + 2..];
                } else {
                    spans.push(Span::styled(rest[bi..].to_string(), base));
                    break;
                }
            }
            _ => {
                spans.push(Span::styled(rest.to_string(), base));
                break;
            }
        }
    }
    spans
}

fn is_table_separator(s: &str) -> bool {
    s.starts_with('|')
        && s.ends_with('|')
        && s.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
        && s.contains('-')
}

fn parse_table_row(s: &str) -> Vec<String> {
    s.trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn render_table(rows: &[Vec<String>], theme: &ThemePalette, max_width: usize) -> Vec<Line<'static>> {
    if rows.is_empty() {
        return vec![];
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let mut widths = vec![3usize; cols];
    for r in rows {
        for (c, cell) in r.iter().enumerate() {
            widths[c] = widths[c].max(cell.chars().count());
        }
    }
    // Cap column widths proportionally if table exceeds viewport
    let total: usize = widths.iter().sum::<usize>() + cols * 3 + 1;
    if max_width > 20 && total > max_width {
        let cap = ((max_width.saturating_sub(cols * 3 + 1)) / cols).max(6);
        for w in &mut widths {
            *w = (*w).min(cap);
        }
    }

    let b = Style::default().fg(theme.border.color());
    let top = format!(
        "  ┌{}┐",
        widths.iter().map(|w| "─".repeat(*w + 2)).collect::<Vec<_>>().join("┬")
    );
    let mid = format!(
        "  ├{}┤",
        widths.iter().map(|w| "─".repeat(*w + 2)).collect::<Vec<_>>().join("┼")
    );
    let bot = format!(
        "  └{}┘",
        widths.iter().map(|w| "─".repeat(*w + 2)).collect::<Vec<_>>().join("┴")
    );

    let mut out = vec![Line::from(Span::styled(top, b))];
    for (r_idx, row) in rows.iter().enumerate() {
        let mut spans = vec![Span::raw("  "), Span::styled("│", b)];
        for (c, w) in widths.iter().enumerate() {
            let cell = row.get(c).map(|s| s.as_str()).unwrap_or("");
            let cut: String = cell.chars().take(*w).collect();
            let pad = w.saturating_sub(cut.chars().count());
            let cell_style = if r_idx == 0 {
                Style::default().fg(theme.accent.color()).add_modifier(Modifier::BOLD)
            } else if cut.eq_ignore_ascii_case("PASS") || cut.starts_with('-') && cut.ends_with('%') || cut.starts_with('+') {
                Style::default().fg(theme.success.color()).add_modifier(Modifier::BOLD)
            } else if cut.eq_ignore_ascii_case("FAIL") {
                Style::default().fg(theme.error.color()).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.fg.color())
            };
            spans.push(Span::styled(format!(" {cut}{} ", " ".repeat(pad)), cell_style));
            spans.push(Span::styled("│", b));
        }
        out.push(Line::from(spans));
        if r_idx == 0 {
            out.push(Line::from(Span::styled(mid.clone(), b)));
        }
    }
    out.push(Line::from(Span::styled(bot, b)));
    out
}

fn render_code_block(lang: &str, body: &[&str], theme: &ThemePalette) -> Vec<Line<'static>> {
    let b = Style::default().fg(theme.border.color());
    let label = if lang.is_empty() { "code" } else { lang };
    let mut out = vec![Line::from(vec![
        Span::raw("  "),
        Span::styled("╭─ ", b),
        Span::styled(label.to_string(), Style::default().fg(theme.accent.color()).add_modifier(Modifier::BOLD)),
        Span::styled(" ────────────────────────", b),
    ])];

    for line in body {
        let mut spans = vec![Span::raw("  "), Span::styled("│ ", b)];
        spans.extend(highlight_code_line(line, theme));
        out.push(Line::from(spans));
    }

    out.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("╰──────────────────────────────────────", b),
    ]));
    out
}

fn highlight_code_line(line: &str, theme: &ThemePalette) -> Vec<Span<'static>> {
    const KEYWORDS: &[&str] = &[
        "fn", "pub", "let", "mut", "const", "struct", "enum", "impl", "trait", "use", "mod",
        "async", "await", "return", "if", "else", "match", "for", "while", "in", "def", "class",
        "import", "from", "export", "function", "interface", "type", "true", "false", "None", "Some", "Ok", "Err",
    ];
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with('#') {
        return vec![Span::styled(
            line.to_string(),
            Style::default().fg(theme.code_comment.color()).add_modifier(Modifier::ITALIC),
        )];
    }

    let mut spans = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut quote_ch = '"';

    let flush = |buf: &mut String, spans: &mut Vec<Span<'static>>| {
        if buf.is_empty() {
            return;
        }
        let tok = std::mem::take(buf);
        let style = if KEYWORDS.contains(&tok.as_str()) {
            Style::default().fg(theme.code_kw.color()).add_modifier(Modifier::BOLD)
        } else if tok.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '_') && tok.chars().any(|c| c.is_ascii_digit()) {
            Style::default().fg(theme.code_num.color())
        } else {
            Style::default().fg(theme.fg.color())
        };
        spans.push(Span::styled(tok, style));
    };

    for ch in line.chars() {
        if in_str {
            cur.push(ch);
            if ch == quote_ch {
                spans.push(Span::styled(
                    std::mem::take(&mut cur),
                    Style::default().fg(theme.code_str.color()),
                ));
                in_str = false;
            }
        } else if ch == '"' || ch == '\'' {
            flush(&mut cur, &mut spans);
            in_str = true;
            quote_ch = ch;
            cur.push(ch);
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else {
            flush(&mut cur, &mut spans);
            spans.push(Span::styled(ch.to_string(), Style::default().fg(theme.fg.color())));
        }
    }
    if in_str {
        spans.push(Span::styled(cur, Style::default().fg(theme.code_str.color())));
    } else {
        flush(&mut cur, &mut spans);
    }
    spans
}

/// Pure-Rust Unicode Mermaid diagram renderer supporting `flowchart`/`graph`, `sequenceDiagram`,
/// and simple bar charts (`xychart-beta` / `bar`).
pub fn render_mermaid(src: &str, theme: &ThemePalette) -> Vec<Line<'static>> {
    let b = Style::default().fg(theme.border.color());
    let acc = Style::default().fg(theme.accent.color()).add_modifier(Modifier::BOLD);
    let fg = Style::default().fg(theme.fg.color());
    let mut out = vec![Line::from(vec![
        Span::raw("  "),
        Span::styled("╭─ ", b),
        Span::styled("mermaid", acc),
        Span::styled(" ────────────────────────", b),
    ])];

    let mut edges: Vec<(String, String, String)> = Vec::new();
    let is_seq = src.lines().any(|l| l.trim().starts_with("sequenceDiagram"));

    let mut labels: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for raw in src.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("flowchart") || l.starts_with("graph") || l.starts_with("sequenceDiagram") || l.starts_with("%%") {
            continue;
        }
        if let Some((lhs, rhs)) = l.split_once("->>").or_else(|| l.split_once("-->")).or_else(|| l.split_once("->")) {
            let from = resolve_mermaid_node(lhs, &mut labels);
            let (label, to) = if let Some((to_part, msg)) = rhs.split_once(':') {
                (msg.trim().to_string(), resolve_mermaid_node(to_part, &mut labels))
            } else if let Some(rest) = rhs.trim().strip_prefix('|') {
                if let Some((lbl, dest)) = rest.split_once('|') {
                    (lbl.trim().to_string(), resolve_mermaid_node(dest, &mut labels))
                } else {
                    (String::new(), resolve_mermaid_node(rhs, &mut labels))
                }
            } else {
                (String::new(), resolve_mermaid_node(rhs, &mut labels))
            };
            if !from.is_empty() && !to.is_empty() {
                edges.push((from, label, to));
            }
        }
    }

    if edges.is_empty() {
        for l in src.lines() {
            out.push(Line::from(vec![Span::raw("  "), Span::styled("│ ", b), Span::styled(l.to_string(), fg)]));
        }
    } else if is_seq {
        for (from, msg, to) in edges {
            let arrow = if msg.is_empty() {
                " ───▶ ".into()
            } else {
                format!(" ──({msg})──▶ ")
            };
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled("│ ", b),
                Span::styled(format!("[{from}]"), Style::default().fg(theme.secondary.color()).add_modifier(Modifier::BOLD)),
                Span::styled(arrow, acc),
                Span::styled(format!("[{to}]"), Style::default().fg(theme.success.color()).add_modifier(Modifier::BOLD)),
            ]));
        }
    } else {
        // Check if edges form a clean linear chain (render horizontally `[A] ──▶ [B] ──▶ [C]`)
        let is_chain = edges.len() <= 4 && edges.windows(2).all(|w| w[0].2 == w[1].0 && w[0].1.is_empty());
        if is_chain {
            let mut spans = vec![Span::raw("  "), Span::styled("│ ", b)];
            for (idx, (from, _, to)) in edges.iter().enumerate() {
                if idx == 0 {
                    spans.push(Span::styled(format!("[ {from} ]"), fg.add_modifier(Modifier::BOLD)));
                }
                spans.push(Span::styled(" ──▶ ", acc));
                spans.push(Span::styled(format!("[ {to} ]"), fg.add_modifier(Modifier::BOLD)));
            }
            out.push(Line::from(spans));
        } else {
            for (from, lbl, to) in edges {
                let arrow = if lbl.is_empty() { " ──▶ ".into() } else { format!(" ─[{lbl}]─▶ ") };
                out.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled("│ ", b),
                    Span::styled(format!("[ {from} ]"), fg.add_modifier(Modifier::BOLD)),
                    Span::styled(arrow, acc),
                    Span::styled(format!("[ {to} ]"), fg.add_modifier(Modifier::BOLD)),
                ]));
            }
        }
    }

    out.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("╰──────────────────────────────────────", b),
    ]));
    out
}

fn resolve_mermaid_node(raw: &str, labels: &mut std::collections::HashMap<String, String>) -> String {
    let s = raw.trim().trim_end_matches(';');
    if let (Some(a), Some(b)) = (s.find('['), s.rfind(']')) {
        let id = s[..a].trim();
        let lbl = s[a + 1..b].trim_matches('"').trim().to_string();
        if !id.is_empty() && !lbl.is_empty() {
            labels.insert(id.to_string(), lbl.clone());
        }
        return lbl;
    }
    if let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) {
        let id = s[..a].trim();
        let lbl = s[a + 1..b].trim_matches('"').trim().to_string();
        if !id.is_empty() && !lbl.is_empty() {
            labels.insert(id.to_string(), lbl.clone());
        }
        return lbl;
    }
    let bare = s.trim_matches('"');
    labels.get(bare).cloned().unwrap_or_else(|| bare.to_string())
}

/// Zero-LLM visual showcase rendered by `/demo`.
pub fn demo_markdown() -> &'static str {
    "# ARH Rich Terminal Showcase\n\n\
     ## 1. Benchmark Comparison Table\n\
     | Pillar | Baseline | ARH | Gain |\n\
     |---|---|---|---|\n\
     | FreeHand + context.prune | 24.9K tok | 16.3K tok | -34.6% |\n\
     | Boa Code Mode (10 calls) | 10 turns | 1 turn | -90.0% |\n\
     | Parallel Read Batching | 189 ms | 59 ms | 3.20x |\n\
     | RRSI Critic OOD Safety | 0% | 100% | PASS |\n\n\
     ## 2. Syntax-Highlighted Rust\n\
     ```rust\n\
     // Google RRSI temporally annealed edit budget\n\
     pub fn annealed_edit_budget(initial: usize, decay: f64, round: u32) -> usize {\n\
         let budget = (initial as f64) * decay.powi(round as i32);\n\
         budget.round().max(1.0) as usize\n\
     }\n\
     ```\n\n\
     ## 3. Inline Patch Diff\n\
     ```diff\n\
     @@ -41,2 +41,3 @@\n\
     - let delay = backoff_ms(attempt);\n\
     + let delay = parse_retry_after_ms(&err).unwrap_or(backoff_ms(attempt));\n\
     + tokio::time::sleep(Duration::from_millis(delay)).await;\n\
     ```\n\n\
     ## 4. Terminal Mermaid Architecture\n\
     ```mermaid\n\
     flowchart LR\n\
       A[\"OSAR Runtime\"] --> B[\"ARH Harness\"]\n\
       B --> C[\"Tasks DAG + Views\"]\n\
     ```\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::builtin_themes;

    #[test]
    fn renders_markdown_tables_code_diffs_and_mermaid() {
        let theme = &builtin_themes()[0];
        let lines = render_markdown(demo_markdown(), theme, 100);
        let flat: String = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(flat.contains("┌"), "expected Unicode table top border");
        assert!(flat.contains("╭─ rust"), "expected Rust code block header");
        assert!(flat.contains("diff: patch"), "expected inline diff card");
        assert!(flat.contains("[ OSAR Runtime ] ──▶ [ ARH Harness ] ──▶ [ Tasks DAG + Views ]"), "expected horizontal Mermaid chain");
        assert_eq!(musaid_mascot_lines(theme).len(), 11);
    }
}
