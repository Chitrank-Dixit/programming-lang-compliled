// file: src/diagnostics.rs
use codespan::{FileId, Files};
use codespan_reporting::diagnostic::{Diagnostic, Label};
use codespan_reporting::term::{self, Config};

pub fn report_error(file_name: &str, source: &str, line: usize, col: usize, msg: &str) {
    let mut files = Files::new();
    let file_id = files.add(file_name.to_string(), source.to_string());

    let diagnostic = Diagnostic::error()
        .with_message(msg)
        .with_labels(vec![
            Label::primary(file_id, (line - 1)..(line))
                .with_message("here"),
        ]);

    let writer = term::termcolor::StandardStream::stderr(term::termcolor::ColorChoice::Auto);
    let config = Config::default();
    let _ = term::emit(&mut writer.lock(), &config, &files, &diagnostic);
}
