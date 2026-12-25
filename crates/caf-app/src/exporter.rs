//! Native Markdown Multi-Format Exporter for CAMark (P5).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub success: bool,
    pub target_path: String,
    pub message: String,
}

pub async fn export_html(
    html_content: String,
    doc_title: String,
    target_path: String,
) -> Result<ExportResult, String> {
    tokio::task::spawn_blocking(move || {
        write_document(&html_content, &doc_title, &target_path, "")?;
        Ok(ExportResult {
            success: true,
            target_path,
            message: "Dokumen HTML berhasil diekspor".to_string(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// True for documents made with the thesis layout; they are set in Times New Roman.
pub fn is_thesis(html_content: &str) -> bool {
    [
        "thesis-cover",
        "thesis-document",
        "skripsi_standar_4433",
        "margins_mm",
    ]
    .iter()
    .any(|marker| html_content.contains(marker))
}

/// Writes a standalone HTML document. `extra_styles` is appended to its style sheet, so a
/// plugin can add its own (docs/adr/0004-pro-extension-point.md).
pub fn write_document(
    html_content: &str,
    doc_title: &str,
    target_path: &str,
    extra_styles: &str,
) -> Result<(), String> {
    let base_font_family = if is_thesis(html_content) {
        r#""Times New Roman", Times, serif"#
    } else {
        r#"-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif"#
    };

    let full_html = format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{}</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css">
  <style>
    body {{
      font-family: {};
      line-height: 1.6;
      color: #1a202c;
      max-width: 860px;
      margin: 40px auto;
      padding: 0 20px;
      background: #ffffff;
    }}
    table {{ width: 100%; border-collapse: collapse; margin: 20px 0; }}
    th, td {{ border: 1px solid #cbd5e0; padding: 8px 12px; text-align: left; }}
    th {{ background-color: #f7fafc; }}
    code {{ background: #edf2f7; padding: 2px 6px; border-radius: 4px; font-family: monospace; font-size: 0.9em; }}
    pre code {{ display: block; padding: 16px; overflow-x: auto; background: #1e293b; color: #f8fafc; border-radius: 6px; }}
    blockquote {{ border-left: 4px solid #06b6d4; margin: 0; padding-left: 16px; color: #4a5568; font-style: italic; }}
    img {{ max-width: 100%; height: auto; }}

    /* Callouts */
    .callout {{
      margin: 1.25em 0;
      padding: 0.75rem 1rem;
      border-left: 4px solid #06b6d4;
      border-radius: 0.375rem;
      background: rgba(6, 182, 212, 0.08);
    }}
    .callout-title {{ font-weight: 700; margin-bottom: 0.25rem; }}
    .callout-body > :first-child {{ margin-top: 0; }}
    .callout-body > :last-child {{ margin-bottom: 0; }}
    .callout-warning, .callout-caution {{ border-left-color: #d97706; background: rgba(217, 119, 6, 0.08); }}
    .callout-danger, .callout-failure, .callout-bug {{ border-left-color: #dc2626; background: rgba(220, 38, 38, 0.08); }}
    .callout-success, .callout-tip {{ border-left-color: #059669; background: rgba(5, 150, 105, 0.08); }}
    .callout-important {{ border-left-color: #9333ea; background: rgba(147, 51, 234, 0.08); }}

    /* Footnotes */
    .footnotes {{ font-size: 0.875em; border-top: 1px solid #e2e8f0; margin-top: 2rem; padding-top: 1rem; color: #475569; }}
    .footnote-ref {{ font-size: 0.75em; vertical-align: super; text-decoration: none; color: #0284c7; }}
    .footnote-back {{ text-decoration: none; margin-left: 0.25rem; }}

    /* Math & Mermaid */
    .katex-display, .katex-block {{ overflow-x: auto; margin: 1em 0; }}
    .mermaid-container, .mermaid-block {{ margin: 1.5em 0; text-align: center; }}
    .mermaid-container svg, .mermaid-block svg {{ max-width: 100%; height: auto; }}
    {}
  </style>
</head>
<body>
  <h1>{}</h1>
  <hr style="border: 0; border-top: 1px solid #e2e8f0; margin: 20px 0;">
  <main>
    {}
  </main>
</body>
</html>"#,
        doc_title, base_font_family, extra_styles, doc_title, html_content
    );

    let path = Path::new(target_path);
    crate::fs_workspace::write_file_atomic(path, full_html.as_bytes())
        .map_err(|e| format!("Failed to export: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_document_structure() {
        let temp_dir = std::env::temp_dir();
        let target_file = temp_dir.join(format!("camark_test_export_{}.html", std::process::id()));
        let target_path = target_file.to_string_lossy().to_string();

        let sample_html = r#"<p>Sample text with <span class="katex">E=mc^2</span></p><div class="callout callout-warning"><div class="callout-title">Peringatan</div><div class="callout-body">Isi callout</div></div>"#;
        write_document(sample_html, "Judul Catatan", &target_path, "").expect("export");

        let content = std::fs::read_to_string(&target_file).unwrap_or_default();
        let _ = std::fs::remove_file(&target_file);

        assert!(content.contains("<title>Judul Catatan</title>"));
        assert!(content.contains("<h1>Judul Catatan</h1>"));
        assert!(content.contains("callout-warning"));
        assert!(content.contains(".callout {"));
        assert!(content.contains(".footnotes {"));
        assert!(!content.contains("@media print"));
    }
}
