use std::path::{Path, PathBuf};

pub fn multipage_pdf(directory: &Path) -> PathBuf {
    let path = directory.join("three-pages.pdf");
    let stream = "BT /F1 16 Tf 24 240 Td (Native reader fixture) Tj ET\n";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
    ];
    for _ in 0..3 {
        objects.push(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 320] \
             /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> \
             /Contents 6 0 R >>"
                .into(),
        );
    }
    objects.push(format!(
        "<< /Length {} >>\nstream\n{stream}endstream",
        stream.len()
    ));
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 7\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    std::fs::write(&path, pdf).unwrap();
    path
}
