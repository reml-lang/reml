//! Parses, validates, and assembles dual-write label and output root arguments.
use super::frontend_input::DualwriteCliOpts;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct DualwriteOptions {
    pub(super) run_label: Option<String>,
    pub(super) case_label: Option<String>,
    pub(super) root: Option<PathBuf>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut DualwriteOptions,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--dualwrite-run-label" => {
            options.run_label = Some(
                args.next()
                    .ok_or("--dualwrite-run-label は値を伴う必要があります")?,
            );
        }
        "--dualwrite-case-label" => {
            options.case_label = Some(
                args.next()
                    .ok_or("--dualwrite-case-label は値を伴う必要があります")?,
            );
        }
        "--dualwrite-root" => {
            options.root = Some(PathBuf::from(
                args.next()
                    .ok_or("--dualwrite-root はパスを伴う必要があります")?,
            ));
        }

        _ => return Ok(false),
    }
    Ok(true)
}

impl DualwriteOptions {
    pub(super) fn validate(&self) -> Result<(), Box<dyn std::error::Error>> {
        if self.run_label.is_some() ^ self.case_label.is_some() {
            return Err("dual-write の run/case ラベルはセットで指定してください".into());
        }

        Ok(())
    }

    pub(super) fn into_cli(self) -> Option<DualwriteCliOpts> {
        self.run_label.map(|run_label| DualwriteCliOpts {
            run_label,
            case_label: self.case_label.expect("validated together"),
            root: self.root,
        })
    }
}
