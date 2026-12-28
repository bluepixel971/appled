//! Prints tables and JSON, and asks questions.

use std::io::{self, Write};

use serde::Serialize;

use crate::Result;

pub fn print_json(value: &impl Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    let text = serde_json::to_string_pretty(value)?;
    writeln!(out, "{text}")?;
    Ok(())
}

pub fn print_table<const N: usize>(
    header: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in format_table(header, rows) {
        writeln!(out, "{line}")?;
    }
    out.flush()?;
    Ok(())
}

pub fn format_table<const N: usize>(
    header: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> Vec<String> {
    let mut table = vec![header.map(str::to_owned)];
    table.extend(rows.into_iter().map(|row| row.map(|cell| printable(&cell))));
    let widths: [usize; N] = std::array::from_fn(|i| {
        table
            .iter()
            .map(|r| r[i].chars().count())
            .max()
            .unwrap_or(0)
    });
    table
        .iter()
        .map(|row| {
            let line: Vec<String> = row
                .iter()
                .zip(widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect();
            line.join("  ").trim_end().to_owned()
        })
        .collect()
}

/// Names come from devices and networks; this keeps them from controlling the terminal.
pub fn printable(text: &str) -> String {
    text.replace(char::is_control, " ")
}

pub fn prompt(question: &str) -> Result<String> {
    print!("{question}");
    io::stdout().flush()?;
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer)? == 0 {
        return Err("cancelled".into());
    }
    Ok(answer.trim().to_owned())
}
