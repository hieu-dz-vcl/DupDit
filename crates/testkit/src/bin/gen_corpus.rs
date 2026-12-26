//! Writes a labelled synthetic benchmark corpus (images + CSV manifests).
//!
//! Usage: `dupdit-gen-corpus <empty_output_dir> [--photos N] [--graphics N] [--seed N]`

use std::path::PathBuf;
use std::process::ExitCode;

use dupdit_testkit::corpus::{CorpusSpec, PairLabel, generate_corpus};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out: Option<PathBuf> = None;
    let mut spec = CorpusSpec::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut number = |name: &str| -> Result<u64, String> {
            iter.next()
                .ok_or_else(|| format!("{name} needs a value"))?
                .parse::<u64>()
                .map_err(|error| format!("{name}: {error}"))
        };
        let parsed = match arg.as_str() {
            "--photos" => number("--photos").map(|v| spec.photo_bases = v as usize),
            "--graphics" => number("--graphics").map(|v| spec.graphic_bases = v as usize),
            "--seed" => number("--seed").map(|v| spec.seed = v),
            "--help" | "-h" => {
                println!(
                    "dupdit-gen-corpus <empty_output_dir> [--photos N] [--graphics N] [--seed N]"
                );
                return ExitCode::SUCCESS;
            }
            other if other.starts_with("--") => Err(format!("unknown option {other}")),
            other => {
                out = Some(PathBuf::from(other));
                Ok(())
            }
        };
        if let Err(message) = parsed {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    }

    let Some(out) = out else {
        eprintln!("missing output directory (see --help)");
        return ExitCode::FAILURE;
    };
    if out.exists()
        && out
            .read_dir()
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        eprintln!("refusing to write into non-empty path {}", out.display());
        return ExitCode::FAILURE;
    }

    let corpus = generate_corpus(&out, &spec);
    println!(
        "corpus: {} images; pairs positive={} hard_negative={} easy_negative={} uncertain={}",
        corpus.images.len(),
        corpus.count(PairLabel::Positive),
        corpus.count(PairLabel::HardNegative),
        corpus.count(PairLabel::EasyNegative),
        corpus.count(PairLabel::Uncertain),
    );
    println!(
        "manifests: {}/images.csv, {}/pairs.csv",
        out.display(),
        out.display()
    );
    ExitCode::SUCCESS
}
